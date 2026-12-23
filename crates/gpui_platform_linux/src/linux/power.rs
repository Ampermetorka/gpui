use ashpd::zbus::{
    Connection, Proxy,
    fdo::PropertiesProxy,
    proxy::{Builder, CacheProperties},
};
use futures::{StreamExt as _, stream};
use gpui::{PowerMode, ThermalState};

use crate::linux::platform::SystemPowerEvent;

// The UPower namespace replaced net.hadess in v0.20; prefer it while retaining
// compatibility with older daemons.
// https://upower.pages.freedesktop.org/power-profiles-daemon/gdbus-org.freedesktop.UPower.PowerProfiles.html
// https://gitlab.freedesktop.org/upower/power-profiles-daemon/-/releases/0.20
const POWER_PROFILES_SERVICES: [(&str, &str); 2] = [
    (
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
    ),
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
];

fn power_mode(profile: &str) -> PowerMode {
    match profile {
        "power-saver" => PowerMode::LowPower,
        "balanced" => PowerMode::Balanced,
        "performance" => PowerMode::HighPower,
        _ => PowerMode::Unknown,
    }
}

/// `degradation` says why the processor can't run at its full speed. It can hold several reasons.
fn thermal_state(degradation: &str) -> ThermalState {
    let reasons = degradation.split(',');
    if reasons.clone().any(|it| it == "high-operating-temperature") {
        ThermalState::Serious
    } else if reasons.clone().any(|it| it == "lap-detected") {
        ThermalState::Fair
    } else {
        ThermalState::Nominal
    }
}

/// Reports changes of the power mode and of the thermal state.
pub(super) async fn monitor_power_profiles(
    connection: &Connection,
    mut on_change: impl FnMut(SystemPowerEvent) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let mut proxies = Vec::new();
    let mut changes = Vec::new();
    for (service, path) in POWER_PROFILES_SERVICES {
        let proxy = Builder::<Proxy<'_>>::new(connection)
            .destination(service)
            .path(path)
            .interface(service)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        let properties = PropertiesProxy::builder(connection)
            .destination(service)
            .path(path)
            .build()
            .await?;
        changes.push(
            properties
                .receive_properties_changed()
                .await?
                .map(|_| ())
                .boxed(),
        );
        changes.push(proxy.receive_owner_changed().await?.map(|_| ()).boxed());
        proxies.push(proxy);
    }
    let mut changes = stream::select_all(changes);
    let mut previous_mode = None;
    let mut previous_thermal_state = ThermalState::Nominal;
    loop {
        // Subscribe before reading, and bypass property caches so service loss
        // cannot leave us reporting the previous owner's profile.
        let mut mode = PowerMode::Unknown;
        let mut state = ThermalState::Nominal;
        for proxy in &proxies {
            match proxy.get_property::<String>("ActiveProfile").await {
                Ok(profile) => {
                    mode = power_mode(&profile);
                    // Daemons older than v0.9 don't have this property.
                    let degradation = proxy.get_property::<String>("PerformanceDegraded").await;
                    state = degradation.map_or(state, |reasons| thermal_state(&reasons));
                    break;
                }
                Err(error) => log::debug!(
                    "could not query power profile from {}: {error}",
                    proxy.destination()
                ),
            }
        }
        if previous_mode != Some(mode) {
            on_change(SystemPowerEvent::ModeChanged(mode))?;
            previous_mode = Some(mode);
        }
        if previous_thermal_state != state {
            on_change(SystemPowerEvent::ThermalStateChanged(state))?;
            previous_thermal_state = state;
        }
        if changes.next().await.is_none() {
            on_change(SystemPowerEvent::ModeChanged(PowerMode::Unknown))?;
            on_change(SystemPowerEvent::ThermalStateChanged(ThermalState::Nominal))?;
            anyhow::bail!("power profile notification streams closed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context as _;
    use futures::{
        channel::mpsc,
        future::{self, Either},
    };
    use std::{
        io::{BufRead as _, BufReader},
        pin::pin,
        process::{Child, Stdio},
        sync::Arc,
        time::Duration,
    };

    struct TestBus(Child);

    impl TestBus {
        #[expect(
            clippy::disallowed_methods,
            reason = "this integration test owns and reaps a real D-Bus daemon"
        )]
        fn start() -> anyhow::Result<(Self, String)> {
            let child = gpui_util::new_std_command("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1"])
                .stdout(Stdio::piped())
                .spawn()?;
            let mut bus = Self(child);
            let stdout = bus
                .0
                .stdout
                .take()
                .context("missing D-Bus address output")?;
            let mut address = String::new();
            BufReader::new(stdout).read_line(&mut address)?;
            Ok((bus, address.trim().to_owned()))
        }
    }

    impl Drop for TestBus {
        fn drop(&mut self) {
            if let Err(error) = self.0.kill() {
                log::warn!("failed to stop test D-Bus daemon: {error}");
            }
            if let Err(error) = self.0.wait() {
                log::warn!("failed to reap test D-Bus daemon: {error}");
            }
        }
    }

    macro_rules! mock_profiles {
        ($name:ident, $interface:literal) => {
            struct $name(Arc<parking_lot::Mutex<String>>);

            #[ashpd::zbus::interface(name = $interface, crate = "ashpd::zbus")]
            impl $name {
                #[zbus(property)]
                fn active_profile(&self) -> String {
                    self.0.lock().clone()
                }
            }
        };
    }

    mock_profiles!(ModernProfiles, "org.freedesktop.UPower.PowerProfiles");
    mock_profiles!(LegacyProfiles, "net.hadess.PowerProfiles");

    #[test]
    fn maps_profiles_without_guessing_unknown_values() {
        for (profile, expected) in [
            ("power-saver", PowerMode::LowPower),
            ("balanced", PowerMode::Balanced),
            ("performance", PowerMode::HighPower),
            ("custom", PowerMode::Unknown),
            ("", PowerMode::Unknown),
        ] {
            assert_eq!(power_mode(profile), expected);
        }
    }

    #[test]
    fn maps_every_reason_for_a_degraded_processor() {
        for (degradation, expected) in [
            ("", ThermalState::Nominal),
            ("unknown", ThermalState::Nominal),
            ("lap-detected", ThermalState::Fair),
            ("high-operating-temperature", ThermalState::Serious),
            (
                "lap-detected,high-operating-temperature",
                ThermalState::Serious,
            ),
        ] {
            assert_eq!(thermal_state(degradation), expected, "{degradation}");
        }
    }

    #[test]
    fn monitors_profiles_and_service_restarts() -> anyhow::Result<()> {
        run_with_timeout(check_service_lifecycle())
    }

    #[test]
    fn monitors_the_temperature() -> anyhow::Result<()> {
        run_with_timeout(check_temperature())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "real D-Bus I/O requires a wall-clock timeout, not a GPUI scheduler timer"
    )]
    fn run_with_timeout(check: impl Future<Output = anyhow::Result<()>>) -> anyhow::Result<()> {
        async_io::block_on(futures::future::select(
            Box::pin(check),
            Box::pin(async {
                async_io::Timer::after(Duration::from_secs(15)).await;
                anyhow::bail!("timed out monitoring mock power profiles")
            }),
        ))
        .factor_first()
        .0
    }

    struct HotDaemon;

    #[ashpd::zbus::interface(name = "org.freedesktop.UPower.PowerProfiles", crate = "ashpd::zbus")]
    impl HotDaemon {
        #[zbus(property)]
        fn active_profile(&self) -> &str {
            "performance"
        }

        #[zbus(property)]
        fn performance_degraded(&self) -> &str {
            "high-operating-temperature"
        }
    }

    async fn check_temperature() -> anyhow::Result<()> {
        let (_bus, address) = TestBus::start()?;
        let (service, path) = POWER_PROFILES_SERVICES[0];
        let server = ashpd::zbus::connection::Builder::address(address.as_str())
            .serve_at(path, HotDaemon)
            .build()
            .await?;
        let connection = ashpd::zbus::connection::Builder::address(address.as_str())
            .build()
            .await?;
        let (sender, mut receiver) = mpsc::unbounded();
        let monitor = pin!(monitor_power_profiles(&connection, |event| {
            sender.unbounded_send(event)?;
            Ok(())
        }));
        let assertions = pin!(async {
            let unknown = SystemPowerEvent::ModeChanged(PowerMode::Unknown);
            assert_eq!(receiver.next().await, Some(unknown));
            server.request_name(service).await?;
            for expected in [
                SystemPowerEvent::ModeChanged(PowerMode::HighPower),
                SystemPowerEvent::ThermalStateChanged(ThermalState::Serious),
            ] {
                assert_eq!(receiver.next().await, Some(expected));
            }
            server.release_name(service).await?;
            for expected in [
                unknown,
                SystemPowerEvent::ThermalStateChanged(ThermalState::Nominal),
            ] {
                assert_eq!(receiver.next().await, Some(expected));
            }
            anyhow::Ok(())
        });
        match future::select(monitor, assertions).await {
            Either::Left((result, _)) => {
                result?;
                anyhow::bail!("power profile monitor stopped early")
            }
            Either::Right((result, _)) => result,
        }
    }

    async fn check_service_lifecycle() -> anyhow::Result<()> {
        let (_bus, address) = TestBus::start()?;
        let modern_profile = Arc::new(parking_lot::Mutex::new("balanced".to_owned()));
        let legacy_profile = Arc::new(parking_lot::Mutex::new("balanced".to_owned()));
        let server = ashpd::zbus::connection::Builder::address(address.as_str())
            .serve_at(
                POWER_PROFILES_SERVICES[0].1,
                ModernProfiles(modern_profile.clone()),
            )
            .serve_at(
                POWER_PROFILES_SERVICES[1].1,
                LegacyProfiles(legacy_profile.clone()),
            )
            .build()
            .await?;
        let connection = ashpd::zbus::connection::Builder::address(address.as_str())
            .build()
            .await?;
        let (sender, mut receiver) = mpsc::unbounded();
        let monitor = pin!(monitor_power_profiles(&connection, |event| {
            let SystemPowerEvent::ModeChanged(mode) = event else {
                anyhow::bail!("unexpected {event:?}");
            };
            sender.unbounded_send(mode)?;
            Ok(())
        }));
        let assertions = pin!(async {
            assert_eq!(receiver.next().await, Some(PowerMode::Unknown));

            for ((service, path), active_profile) in POWER_PROFILES_SERVICES
                .into_iter()
                .zip([&modern_profile, &legacy_profile])
            {
                server.request_name(service).await?;
                assert_eq!(receiver.next().await, Some(PowerMode::Balanced));
                for (profile, expected) in [
                    ("power-saver", PowerMode::LowPower),
                    ("performance", PowerMode::HighPower),
                    ("custom", PowerMode::Unknown),
                    ("balanced", PowerMode::Balanced),
                ] {
                    *active_profile.lock() = profile.to_owned();
                    server
                        .emit_signal(
                            None::<&str>,
                            path,
                            "org.freedesktop.DBus.Properties",
                            "PropertiesChanged",
                            &(
                                service,
                                gpui_util::collections::FxHashMap::from_iter([(
                                    "ActiveProfile",
                                    ashpd::zbus::Variant::from(profile),
                                )]),
                                Vec::<&str>::new(),
                            ),
                        )
                        .await?;
                    assert_eq!(receiver.next().await, Some(expected));
                }
                server.release_name(service).await?;
                assert_eq!(receiver.next().await, Some(PowerMode::Unknown));
                server.request_name(service).await?;
                assert_eq!(receiver.next().await, Some(PowerMode::Balanced));
                server.release_name(service).await?;
                assert_eq!(receiver.next().await, Some(PowerMode::Unknown));
            }
            *legacy_profile.lock() = "power-saver".to_owned();
            *modern_profile.lock() = "performance".to_owned();
            server.request_name(POWER_PROFILES_SERVICES[1].0).await?;
            assert_eq!(receiver.next().await, Some(PowerMode::LowPower));
            server.request_name(POWER_PROFILES_SERVICES[0].0).await?;
            assert_eq!(receiver.next().await, Some(PowerMode::HighPower));
            server.release_name(POWER_PROFILES_SERVICES[0].0).await?;
            assert_eq!(receiver.next().await, Some(PowerMode::LowPower));
            server.release_name(POWER_PROFILES_SERVICES[1].0).await?;
            assert_eq!(receiver.next().await, Some(PowerMode::Unknown));
            anyhow::Ok(())
        });
        // The monitor only returns on error, so dropping it once the assertions finish stops it.
        match future::select(monitor, assertions).await {
            Either::Left((result, _)) => {
                result?;
                anyhow::bail!("power mode monitor stopped early")
            }
            Either::Right((result, _)) => result,
        }
    }
}
