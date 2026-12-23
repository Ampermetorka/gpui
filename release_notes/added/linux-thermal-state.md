gpui_platform_linux: Report the thermal state on Linux through
`App::thermal_state` and `App::on_thermal_state_change`. While the system is close
to overheating, `WindowOptions::thermal_frame_interval` now limits the frame rate
there too.
