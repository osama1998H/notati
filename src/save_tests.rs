use super::*;

#[test]
fn typing_waits_for_a_quiet_moment_then_writes() {
    let mut s = Save::Clean;
    assert_eq!(s.step(Event::Edited { now: 1.0 }), Some(Effect::WakeAt(1.0 + DELAY)));
    assert_eq!(s.step(Event::Tick { now: 1.2 }), None, "not yet due");
    assert_eq!(s.step(Event::Edited { now: 1.3 }), Some(Effect::WakeAt(1.3 + DELAY)), "each keystroke pushes it back");
    assert_eq!(s.step(Event::Tick { now: 1.0 + DELAY }), None, "the old deadline no longer counts");
    assert_eq!(s.step(Event::Tick { now: 1.3 + DELAY }), Some(Effect::Write));
    assert_eq!(s.step(Event::Written(Ok(()))), None);
    assert_eq!(s, Save::Clean);
}

#[test]
fn flush_writes_only_when_dirty() {
    let mut s = Save::Clean;
    assert_eq!(s.step(Event::Flush), None);
    s.step(Event::Edited { now: 0.0 });
    assert_eq!(s.step(Event::Flush), Some(Effect::Write));
}

#[test]
fn a_failed_write_stays_dirty_and_retries_on_flush() {
    let mut s = Save::Clean;
    s.step(Event::Edited { now: 0.0 });
    s.step(Event::Written(Err("disk full".into())));
    assert_eq!(s, Save::Failed { error: "disk full".into() });
    assert!(s.is_dirty());
    assert_eq!(s.step(Event::Tick { now: 99.0 }), None, "no busy retry loop");
    assert_eq!(s.step(Event::Flush), Some(Effect::Write));
}
