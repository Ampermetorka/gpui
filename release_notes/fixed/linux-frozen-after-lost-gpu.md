gpui_platform_linux, gpui_renderer_wgpu: Draw windows again after the GPU is lost.
On Wayland, a window stayed frozen even if the GPU came back at once. If no GPU
comes back within five seconds, a software driver draws the window from then on.
