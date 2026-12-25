gpui: `FileDropEvent` has two new cases for images and text from other programs.
Code that matches every case has to handle `ContentEntered` and `ContentSubmit`.
Windows only get them after `Window::accept_external_content`.
