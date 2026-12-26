//! This test synthesizes keys. Run only on a throwaway X server.
//! XDG_SESSION_TYPE=x11 xvfb-run -a cargo test remap::x11::tests::isolated_x11 -- --ignored --test-threads=1
use super::*;
use crate::{remap::Remapper, Shortcut};
use std::time::{Duration, Instant};
use x11rb::{
    protocol::xproto::{CreateWindowAux, EventMask, InputFocus, WindowClass},
    COPY_DEPTH_FROM_PARENT,
};

fn input(conn: &RustConnection, keys: &[u8]) -> Result<()> {
    for &code in keys {
        conn.xtest_fake_input(KEY_PRESS_EVENT, code, 0, NONE, 0, 0, 0)?;
    }
    for &code in keys.iter().rev() {
        conn.xtest_fake_input(KEY_RELEASE_EVENT, code, 0, NONE, 0, 0, 0)?;
    }
    conn.flush()?;
    Ok(())
}

fn presses(conn: &RustConnection) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(100) {
        while let Some(event) = conn.poll_for_event()? {
            if let Event::KeyPress(key) = event {
                result.push(key.detail);
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok(result)
}

fn wait_failure(remap: &mut Remapper) -> String {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(err) = remap.poll_error() {
            return err;
        }
        assert!(Instant::now() < deadline, "The layout did not deactivate.");
        thread::sleep(Duration::from_millis(5));
    }
}

fn bind(code: u16, control: bool) -> Action {
    Action::Shortcut(Shortcut {
        code,
        control,
        command: false,
        shift: false,
        option: false,
    })
}

#[test]
#[ignore = "synthesizes input, use an isolated Xvfb display"]
fn isolated_x11() -> Result<()> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let window = conn.generate_id()?;
    let attrs = CreateWindowAux::new().event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE);
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        100,
        100,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &attrs,
    )?
    .check()?;
    conn.map_window(window)?.check()?;
    conn.set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)?
        .check()?;

    let mut remap = Remapper::new();
    let actions = HashMap::from([
        (38, bind(56, false)),
        (56, bind(54, true)),
        (40, Action::Disabled),
    ]);
    remap.start(actions.clone())?;
    assert!(
        Remapper::new().start(actions.clone()).is_err(),
        "another instance owns emergency revert"
    );
    input(&conn, &[38])?; // A -> B must not cascade into Ctrl+C
    assert_eq!(presses(&conn)?, [56]);
    input(&conn, &[56])?;
    assert_eq!(presses(&conn)?, [37, 54]);
    input(&conn, &[40])?;
    assert!(presses(&conn)?.is_empty());
    input(&conn, &[37, 38])?; // Ctrl+A stays Ctrl+A
    assert_eq!(presses(&conn)?, [37, 38]);
    // A second, unrelated key arriving during a bound press must survive.
    input(&conn, &[38, 24])?;
    let mut overlap = presses(&conn)?;
    overlap.sort();
    assert_eq!(overlap, [24, 56]);
    input(&conn, &[38, 56])?;
    let mut overlap = presses(&conn)?;
    overlap.sort();
    assert_eq!(overlap, [37, 54, 56]);
    conn.xtest_fake_input(KEY_PRESS_EVENT, 40, 0, NONE, 0, 0, 0)?
        .check()?;
    thread::sleep(Duration::from_millis(870));
    conn.xtest_fake_input(KEY_RELEASE_EVENT, 40, 0, NONE, 0, 0, 0)?
        .check()?;
    assert!(
        presses(&conn)?.is_empty(),
        "disabled key leaked during auto-repeat"
    );
    conn.xtest_fake_input(KEY_PRESS_EVENT, 56, 0, NONE, 0, 0, 0)?
        .check()?;
    thread::sleep(Duration::from_millis(880));
    conn.xtest_fake_input(KEY_RELEASE_EVENT, 56, 0, NONE, 0, 0, 0)?
        .check()?;
    assert_eq!(presses(&conn)?, [37, 54], "holding B invoked Ctrl+C twice");
    input(&conn, &[66])?; // Caps Lock
    input(&conn, &[38])?;
    assert_eq!(presses(&conn)?, [66, 56]);
    input(&conn, &[66])?;
    input(&conn, &[37, 64, 133, 9])?;
    assert!(wait_failure(&mut remap).contains("Emergency"));
    let _ = presses(&conn)?;
    input(&conn, &[38])?;
    assert_eq!(presses(&conn)?, [38]);

    remap.start(HashMap::from([(38, bind(38, true))]))?;
    conn.xtest_fake_input(KEY_PRESS_EVENT, 38, 0, NONE, 0, 0, 0)?
        .check()?;
    let held_shortcut = presses(&conn)?;
    conn.xtest_fake_input(KEY_RELEASE_EVENT, 38, 0, NONE, 0, 0, 0)?
        .check()?;
    assert_eq!(held_shortcut, [37, 38], "A -> Ctrl+A while A remains down");

    remap.start(HashMap::from([(40, Action::Shell("exit 17".into()))]))?;
    input(&conn, &[40])?;
    assert!(wait_failure(&mut remap).contains("17"));
    remap.start(actions.clone())?;
    remap.stop();
    input(&conn, &[40])?;
    assert_eq!(presses(&conn)?, [40]);
    // Failure to grab one configured key must roll back the entire layout.
    conn.grab_key(
        false,
        root,
        ModMask::from(0u16),
        38u8,
        GrabMode::ASYNC,
        GrabMode::ASYNC,
    )?
    .check()?;
    assert!(remap.start(actions.clone()).is_err());
    conn.ungrab_key(38u8, root, ModMask::ANY)?.check()?;
    remap.start(actions)?;
    drop(remap);
    input(&conn, &[38])?;
    assert_eq!(presses(&conn)?, [38]);
    Ok(())
}
