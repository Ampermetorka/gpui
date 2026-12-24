use std::borrow::Cow;

use gpui::SystemNotification;
use windows::Data::Xml::Dom::XmlDocument;

const MAX_BUTTONS: usize = 5;
const MAX_XML_BYTES: usize = 12 * 1024;
// Two 1024-character text nodes can take 10 KiB. Reserve 512 bytes for markup.
// A quote in a button label takes six bytes as &quot;.
const SHORT_LABEL_CHARS: usize = (MAX_XML_BYTES - 2 * 1024 * 5 - 512) / (MAX_BUTTONS * 6);

pub(super) fn visible(notification: &SystemNotification) -> Cow<'_, SystemNotification> {
    if notification.actions.len() <= MAX_BUTTONS {
        return Cow::Borrowed(notification);
    }
    Cow::Owned(SystemNotification {
        tag: notification.tag.clone(),
        title: notification.title.clone(),
        body: notification.body.clone(),
        actions: notification.actions[..MAX_BUTTONS].to_vec(),
    })
}

pub(super) fn shorten_if_needed(
    notification: &mut Cow<'_, SystemNotification>,
    document: &XmlDocument,
) -> windows::core::Result<bool> {
    if notification
        .actions
        .iter()
        .all(|action| action.label.len() <= SHORT_LABEL_CHARS)
        || document.GetXml()?.to_string().len() <= MAX_XML_BYTES
    {
        return Ok(false);
    }
    for action in &mut notification.to_mut().actions {
        if let Some((end, _)) = action.label.char_indices().nth(SHORT_LABEL_CHARS) {
            action.label = (&action.label[..end]).into();
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use gpui::{SystemNotification, SystemNotificationAction};
    use windows::Data::Xml::Dom::{XmlDocument, XmlElement};
    use windows::core::{Interface as _, Result, h};

    use super::super::toast_document;

    fn notification(count: usize, label: &str) -> SystemNotification {
        SystemNotification {
            tag: "chat".into(),
            title: "Alice".into(),
            body: "Hi".into(),
            actions: (0..count)
                .map(|index| SystemNotificationAction {
                    id: index.to_string().into(),
                    label: format!("{index} {label}").into(),
                })
                .collect(),
        }
    }

    #[test]
    fn toast_keeps_the_first_five_buttons_in_order() -> Result<()> {
        for count in [0, 1, 5, 6, 9] {
            let document = toast_document(&notification(count, "Open"))?;
            let buttons = document.GetElementsByTagName(h!("action"))?;
            assert_eq!(buttons.Length()? as usize, count.min(5));
            for index in 0..buttons.Length()? {
                let button: XmlElement = buttons.Item(index)?.cast()?;
                let label = button.GetAttribute(h!("content"))?.to_string();
                let argument = button.GetAttribute(h!("arguments"))?.to_string();
                assert_eq!(label, format!("{index} Open"));
                assert_eq!(argument, index.to_string());
            }
        }
        Ok(())
    }

    #[test]
    fn toast_fits_with_escaped_button_labels() -> Result<()> {
        let mut message = notification(5, &"\"&📩".repeat(512));
        message.title = "&".repeat(1024).into();
        message.body = message.title.clone();
        let xml = toast_document(&message)?.GetXml()?;
        assert!(xml.to_string().len() <= 12 * 1024);
        let document = XmlDocument::new()?;
        document.LoadXml(&xml)?;
        let buttons = document.GetElementsByTagName(h!("action"))?;
        assert_eq!(buttons.Length()?, 5);
        for (index, action) in message.actions.iter().enumerate() {
            let button: XmlElement = buttons.Item(index as u32)?.cast()?;
            let label = button.GetAttribute(h!("content"))?.to_string();
            assert!(label.contains('📩'));
            assert!(action.label.starts_with(label.as_str()));
        }
        Ok(())
    }

    #[test]
    fn toast_preserves_long_labels_that_fit() -> Result<()> {
        let label = "Открыть <чат> & ".repeat(10);
        let document = toast_document(&notification(1, &label))?;
        let buttons = document.GetElementsByTagName(h!("action"))?;
        let button: XmlElement = buttons.Item(0)?.cast()?;
        let text = button.GetAttribute(h!("content"))?.to_string();
        assert_eq!(text, format!("0 {label}"));
        Ok(())
    }
}
