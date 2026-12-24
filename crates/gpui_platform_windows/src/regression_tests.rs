use std::path::PathBuf;

use anyhow::Result;
use gpui::SharedString;
use smallvec::smallvec;
use windows::Win32::{
    Foundation::RPC_E_CHANGED_MODE,
    System::Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED},
};

use crate::{destination_list::update_jump_list, util::ComApartment};

#[test]
fn jump_list_initializes_com_on_fresh_thread() -> Result<()> {
    let _serialized = crate::WindowsPlatform::lock_desktop_for_test();
    std::thread::spawn(|| -> Result<()> {
        update_jump_list(&[], &[])?;
        update_jump_list(
            &[smallvec![PathBuf::from(r"C:\App Data")]],
            &[SharedString::from("New Window")],
        )?;
        let _mta = ComApartment::new(COINIT_MULTITHREADED)?;
        Ok(())
    })
    .join()
    .expect("jump list worker thread panicked")?;
    Ok(())
}

#[test]
fn jump_list_succeeds_with_existing_mta_apartment() -> Result<()> {
    let _serialized = crate::WindowsPlatform::lock_desktop_for_test();
    std::thread::spawn(|| -> Result<()> {
        let _com = ComApartment::new(COINIT_MULTITHREADED)?;
        update_jump_list(
            &[smallvec![PathBuf::from(r"C:\App Data")]],
            &[SharedString::from("New Window")],
        )?;
        let err = ComApartment::new(COINIT_APARTMENTTHREADED)
            .err()
            .expect("existing MTA apartment should remain initialized");
        assert_eq!(err.code(), RPC_E_CHANGED_MODE);
        Ok(())
    })
    .join()
    .expect("jump list MTA thread panicked")?;
    Ok(())
}

#[test]
fn teardown_unwinds_in_com_order_for_every_init_stage() {
    use crate::window::direct_manipulation::{TeardownStep, run_teardown};

    let collect =
        |handler_cookie: Option<u32>, has_viewport: bool, enabled: bool, activated: bool| {
            let mut steps = Vec::new();
            run_teardown(handler_cookie, has_viewport, enabled, activated, |step| {
                steps.push(step);
            });
            steps
        };

    assert_eq!(collect(None, false, false, false), vec![]);
    assert_eq!(
        collect(None, false, false, true),
        vec![TeardownStep::Deactivate]
    );
    assert_eq!(
        collect(None, true, false, false),
        vec![TeardownStep::Abandon]
    );
    assert_eq!(
        collect(None, true, false, true),
        vec![TeardownStep::Abandon, TeardownStep::Deactivate]
    );
    assert_eq!(
        collect(None, true, true, true),
        vec![
            TeardownStep::Stop,
            TeardownStep::Abandon,
            TeardownStep::Deactivate,
        ]
    );
    assert_eq!(
        collect(Some(42), true, true, true),
        vec![
            TeardownStep::RemoveEventHandler(42),
            TeardownStep::Stop,
            TeardownStep::Abandon,
            TeardownStep::Deactivate,
        ]
    );
}

#[test]
fn transform_reset_clears_state_before_reentrant_ready() {
    crate::window::direct_manipulation::DirectManipulationEventHandler::assert_transform_reset_clears_state();
}
