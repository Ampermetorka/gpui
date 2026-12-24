use windows::Data::Xml::Dom::XmlElement;

use super::*;

#[test]
fn toast_keeps_action_ids_that_xml_cannot_hold() -> windows::core::Result<()> {
    let ids = ["open", "op\u{1b}en", ""];
    let notification = SystemNotification {
        tag: "tag".into(),
        title: "Title".into(),
        body: "Body".into(),
        actions: ids
            .map(|id| gpui::SystemNotificationAction {
                id: id.into(),
                label: "Open".into(),
            })
            .into(),
    };

    let document = XmlDocument::new()?;
    document.LoadXml(&toast_document(&notification)?.GetXml()?)?;

    let elements = document.GetElementsByTagName(h!("action"))?;
    for (index, id) in ids.iter().enumerate() {
        let element: XmlElement = elements.Item(index as u32)?.cast()?;
        let argument = element.GetAttribute(h!("arguments"))?.to_string();
        let received = action_id(&notification.actions, &argument);
        assert_eq!(received.as_deref(), Some(*id));
    }
    // A click on the toast itself has no argument.
    assert_eq!(action_id(&notification.actions, ""), None);
    Ok(())
}
