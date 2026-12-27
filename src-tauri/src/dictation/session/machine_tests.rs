use super::*;
use DictationErrorCode as Code;
use DictationPhase as Phase;
use TriggerMode::{Auto, Hold, Toggle};

const CFG: Cfg = Cfg { enabled: true, max_ms: 60_000, polish_ms: 8_000, edit: false };
const TEXT: Event = Event::Recognized { id: 1, result: Ok(Recognized::Text { cloud: false }) };

fn press(mode: TriggerMode) -> Event {
    Event::Press { mode, cfg: CFG }
}
fn release(mode: TriggerMode) -> Event {
    Event::Release { mode, held: 0 }
}
fn recorded(id: u32) -> Event {
    Event::Recorded { id, ms: 2_000, silent: false }
}

struct Rig {
    m: Machine,
    now: Ms,
}

impl Rig {
    fn new() -> Rig {
        Rig { m: Machine::default(), now: 1_000 }
    }
    fn at(&mut self, after: Ms, e: Event) -> Vec<Effect> {
        self.now += after;
        self.m.step(self.now, e)
    }
    fn phase(&self) -> Phase {
        self.m.view().phase
    }
    /// A live recording by a tap in `auto`.
    fn latched(id: u32) -> Rig {
        let mut r = Rig::new();
        r.m.last_id = id - 1;
        r.at(0, press(Auto));
        r.at(100, release(Auto));
        r.at(50, Event::MicLive { id });
        r
    }
}

#[test]
fn the_microphone_opens_before_anything_else() {
    let mut r = Rig::new();
    let fx = r.at(0, press(Auto));
    assert_eq!(fx, [Effect::OpenMic { id: 1, edit: false }, Effect::Prepare { id: 1 }]);
    assert_eq!(r.phase(), Phase::Starting);
    r.at(80, Event::MicLive { id: 1 });
    assert_eq!(r.phase(), Phase::Listening);
}

#[test]
fn disabled_does_nothing() {
    let mut r = Rig::new();
    let off = Cfg { enabled: false, ..CFG };
    assert!(r.at(0, Event::Press { mode: Auto, cfg: off }).is_empty());
    assert!(r.at(10, release(Auto)).is_empty());
    assert!(r.at(10, Event::Toggle { cfg: off }).is_empty());
    assert_eq!(r.phase(), Phase::Idle);
}

#[test]
fn auto_short_press_latches_and_the_next_press_stops() {
    let mut r = Rig::latched(1);
    assert_eq!(r.phase(), Phase::Listening);
    assert_eq!(r.at(2_000, press(Auto)), [Effect::CloseMic { id: 1 }]);
    assert!(r.at(60, release(Auto)).is_empty(), "the release of the stopping press means nothing");
    assert_eq!(r.phase(), Phase::Transcribing);
}

#[test]
fn auto_long_press_is_push_to_talk() {
    let mut r = Rig::new();
    r.at(0, press(Auto));
    r.at(80, Event::MicLive { id: 1 });
    assert_eq!(r.at(HOLD_MS, release(Auto)), [Effect::CloseMic { id: 1 }]);
}

#[test]
fn hold_stops_on_release_and_toggle_ignores_it() {
    let mut r = Rig::new();
    r.at(0, press(Hold));
    assert_eq!(r.at(50, release(Hold)), [Effect::CloseMic { id: 1 }]);
    let mut r = Rig::new();
    r.at(0, press(Toggle));
    assert!(r.at(5_000, release(Toggle)).is_empty());
    assert_eq!(r.at(100, press(Toggle)), [Effect::CloseMic { id: 1 }]);
}

#[test]
fn autorepeat_neither_stops_nor_restarts() {
    let mut r = Rig::new();
    r.at(0, press(Hold));
    assert!(r.at(900, press(Hold)).is_empty(), "slowest first repeat");
    for _ in 0..100 {
        assert!(r.at(33, press(Hold)).is_empty());
    }
    assert_eq!(r.at(10, release(Hold)), [Effect::CloseMic { id: 1 }]);
    // The press that stops a latched dictation repeats too: it must not start another one.
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    for _ in 0..20 {
        assert!(r.at(33, press(Auto)).is_empty());
    }
    assert!(!r.m.recording());
}

#[test]
fn a_lost_release_does_not_hang_push_to_talk() {
    let mut r = Rig::new();
    r.at(0, press(Hold));
    r.at(50, Event::MicLive { id: 1 });
    // The release never came (the key went up on the lock screen): the next press stops.
    assert_eq!(r.at(REPEAT_MS + 1, press(Hold)), [Effect::CloseMic { id: 1 }]);
}

#[test]
fn a_release_of_another_trigger_is_not_ours() {
    let mut r = Rig::new();
    r.at(0, press(Hold));
    assert!(r.at(500, release(Auto)).is_empty());
    assert!(r.m.recording());
}

#[test]
fn an_accidental_press_leaves_no_error() {
    let mut r = Rig::new();
    r.at(0, press(Hold));
    r.at(120, release(Hold));
    assert_eq!(r.at(50, Event::Recorded { id: 1, ms: 90, silent: false }), [Effect::Forget { id: 1 }]);
    assert_eq!(r.phase(), Phase::Idle);
    // Held for seconds while the headset was waking up: that is worth a word.
    let mut r = Rig::new();
    r.at(0, press(Hold));
    r.at(2_000, release(Hold));
    r.at(50, Event::Recorded { id: 1, ms: 0, silent: true });
    assert_eq!(r.m.view().error, Some(Code::NoSpeech));
}

#[test]
fn the_whole_way_without_and_with_the_cloud() {
    let mut r = Rig::latched(1);
    r.at(1_000, press(Auto));
    assert_eq!(r.at(30, recorded(1)), [Effect::Recognize { id: 1 }]);
    assert_eq!(r.at(30, TEXT), [Effect::Insert { id: 1 }]);
    assert_eq!(r.phase(), Phase::Inserting);
    assert_eq!(r.at(30, Event::Inserted { id: 1, end: InsertEnd::Done }), [Effect::Done { id: 1 }]);
    assert_eq!(r.phase(), Phase::Idle);

    let mut r = Rig::latched(1);
    r.at(1_000, press(Auto));
    r.at(30, recorded(1));
    assert_eq!(r.at(30, Event::Recognized { id: 1, result: Ok(Recognized::Text { cloud: true }) }), [Effect::Polish { id: 1 }]);
    assert_eq!(r.phase(), Phase::Polishing);
    assert_eq!(r.at(30, Event::Polished { id: 1, notice: true }), [Effect::Insert { id: 1 }]);
    r.at(30, Event::Inserted { id: 1, end: InsertEnd::Done });
    assert_eq!((r.phase(), r.m.view().notice), (Phase::Inserting, Some(Notice::Polish)), "the remark stays a moment");
    r.at(2_000, Event::Tick);
    assert_eq!(r.phase(), Phase::Idle);
}

#[test]
fn a_press_while_the_last_text_is_processed_starts_a_new_dictation() {
    for stage in 0..4 {
        let mut r = Rig::latched(1);
        r.at(1_000, press(Auto));
        r.at(10, release(Auto));
        let steps = [
            recorded(1),
            Event::Recognized { id: 1, result: Ok(Recognized::Text { cloud: true }) },
            Event::Polished { id: 1, notice: false },
        ];
        for e in &steps[..stage] {
            r.at(10, *e);
        }
        assert_eq!(r.at(10, press(Auto)), [Effect::OpenMic { id: 2, edit: false }, Effect::Prepare { id: 2 }], "stage {stage}");
        assert_eq!((r.phase(), r.m.view().id), (Phase::Starting, 2));
        // The first text still arrives.
        let mut fx = Vec::new();
        for e in &steps[stage..] {
            fx.extend(r.at(10, *e));
        }
        if stage < 3 {
            assert_eq!(fx.last(), Some(&Effect::Insert { id: 1 }));
        }
        assert_eq!(r.at(10, Event::Inserted { id: 1, end: InsertEnd::Done }), [Effect::Done { id: 1 }]);
        assert_eq!(r.m.view().id, 2, "and the recording goes on");
        assert!(r.m.recording());
    }
}

#[test]
fn texts_are_processed_in_the_order_they_were_spoken() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, release(Auto));
    r.at(10, press(Auto)); // id 2
    r.at(10, release(Auto));
    r.at(500, press(Auto)); // stop 2
    // The second recording is closed first; it waits for the first.
    assert!(r.at(10, recorded(2)).is_empty());
    assert_eq!(r.at(10, recorded(1)), [Effect::Recognize { id: 1 }]);
    assert_eq!(r.at(10, TEXT), [Effect::Insert { id: 1 }]);
    assert_eq!(r.at(10, Event::Inserted { id: 1, end: InsertEnd::Done }), [Effect::Done { id: 1 }, Effect::Recognize { id: 2 }]);
}

#[test]
fn a_late_result_of_a_cancelled_dictation_is_never_inserted() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, recorded(1));
    assert_eq!(r.at(10, Event::Cancel), [Effect::Forget { id: 1 }]);
    assert_eq!(r.phase(), Phase::Idle);
    assert!(r.at(10, TEXT).is_empty());
    r.at(10, release(Auto));
    r.at(10, press(Auto)); // id 2
    assert!(r.at(10, TEXT).is_empty(), "not into the next one either");
    assert!(r.at(10, Event::Polished { id: 1, notice: false }).is_empty());
    assert!(r.at(10, Event::Inserted { id: 1, end: InsertEnd::Done }).is_empty());
    assert!(r.at(10, Event::MicFailed { id: 1, code: Code::NoMic }).is_empty());
    assert!(r.at(10, Event::MicLost { id: 1 }).is_empty());
    assert_eq!((r.phase(), r.m.view().id), (Phase::Starting, 2));
}

#[test]
fn escape_drops_the_recording_but_not_the_text_before_it() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, release(Auto));
    r.at(10, recorded(1));
    r.at(10, press(Auto)); // id 2 records while 1 is recognised
    assert_eq!(r.at(10, Event::Cancel), [Effect::Forget { id: 2 }]);
    assert_eq!(r.at(10, TEXT), [Effect::Insert { id: 1 }]);
}

#[test]
fn abort_drops_everything() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, release(Auto));
    r.at(10, press(Auto));
    assert_eq!(r.at(10, Event::Abort), [Effect::Forget { id: 2 }, Effect::Forget { id: 1 }]);
    assert!(!r.m.busy());
}

#[test]
fn no_model_and_microphone_errors_end_the_start() {
    for (e, code) in [
        (Event::NoModel { id: 1, code: Code::NoModel }, Code::NoModel),
        (Event::NoModel { id: 1, code: Code::ModelLoading }, Code::ModelLoading),
        (Event::MicFailed { id: 1, code: Code::MicDenied }, Code::MicDenied),
        (Event::Crashed { id: 1 }, Code::Failed),
    ] {
        let mut r = Rig::new();
        r.at(0, press(Auto));
        assert_eq!(r.at(10, e), [Effect::Forget { id: 1 }]);
        assert_eq!((r.phase(), r.m.view().error), (Phase::Error, Some(code)));
        assert!(!r.m.busy(), "Escape is free again");
        // An error on screen does not block the next press.
        r.at(10, release(Auto));
        assert_eq!(r.at(10, press(Auto)).first(), Some(&Effect::OpenMic { id: 2, edit: false }));
        assert_eq!(r.m.view().error, None);
    }
}

#[test]
fn a_lost_microphone_keeps_what_was_said() {
    let mut r = Rig::latched(1);
    assert_eq!(r.at(3_000, Event::MicLost { id: 1 }), [Effect::CloseMic { id: 1 }]);
    assert_eq!(r.at(10, recorded(1)), [Effect::Recognize { id: 1 }]);
    // Nothing usable was recorded: say why.
    let mut r = Rig::latched(1);
    r.at(100, Event::MicLost { id: 1 });
    r.at(10, Event::Recorded { id: 1, ms: 40, silent: true });
    assert_eq!(r.m.view().error, Some(Code::MicLost));
}

#[test]
fn silence_ends_a_latched_recording_only() {
    let mut r = Rig::latched(1);
    assert_eq!(r.at(3_000, Event::Silence { id: 1 }), [Effect::CloseMic { id: 1 }]);
    let mut r = Rig::new();
    r.at(0, press(Hold));
    r.at(50, Event::MicLive { id: 1 });
    assert!(r.at(1_000, Event::Silence { id: 1 }).is_empty());
}

#[test]
fn the_length_limit_and_the_lock_screen_stop_and_recognise() {
    let mut r = Rig::latched(1);
    for _ in 0..59 {
        assert!(r.at(1_000, Event::Tick).is_empty());
    }
    assert_eq!(r.at(1_000, Event::Tick), [Effect::CloseMic { id: 1 }]);
    let mut r = Rig::latched(1);
    assert_eq!(r.at(1_000, Event::Locked), [Effect::CloseMic { id: 1 }]);
    assert!(Rig::new().at(0, Event::Locked).is_empty());
}

#[test]
fn sleep_closes_the_recording_and_moves_the_watchdogs() {
    let mut r = Rig::latched(1);
    assert_eq!(r.at(3_600_000, Event::Tick), [Effect::CloseMic { id: 1 }]);
    r.at(10, recorded(1));
    assert_eq!(r.phase(), Phase::Transcribing);
    // An hour of sleep during recognition is not a hung recogniser.
    r.at(3_600_000, Event::Tick);
    assert_eq!(r.phase(), Phase::Transcribing);
    assert_eq!(r.at(10, TEXT), [Effect::Insert { id: 1 }]);
}

/// Every phase ends by itself when its worker never answers.
#[test]
fn no_phase_is_eternal() {
    let starts: [&[Event]; 6] = [
        &[],
        &[Event::MicLive { id: 1 }],
        &[Event::MicLive { id: 1 }, Event::Toggle { cfg: CFG }],
        &[Event::Toggle { cfg: CFG }, recorded(1)],
        &[Event::Toggle { cfg: CFG }, recorded(1), Event::Recognized { id: 1, result: Ok(Recognized::Text { cloud: true }) }],
        &[Event::Toggle { cfg: CFG }, recorded(1), TEXT],
    ];
    for (n, events) in starts.iter().enumerate() {
        let mut r = Rig::new();
        r.at(0, press(Toggle));
        for e in *events {
            r.at(10, *e);
        }
        for _ in 0..600 {
            r.at(1_000, Event::Tick);
        }
        assert_eq!(r.phase(), Phase::Idle, "case {n}");
        assert_eq!(r.m.next_deadline(), None);
    }
}

#[test]
fn a_hung_cloud_pass_inserts_the_local_text() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, recorded(1));
    r.at(10, Event::Recognized { id: 1, result: Ok(Recognized::Text { cloud: true }) });
    assert_eq!(r.at(8_000, Event::Tick), [Effect::Insert { id: 1 }]);
    assert!(r.at(10, Event::Polished { id: 1, notice: false }).is_empty(), "the late answer does not insert twice");
    assert_eq!(r.m.view().notice, Some(Notice::PolishTimeout));
}

#[test]
fn a_text_that_could_not_be_inserted_is_reported_as_copied() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, release(Auto));
    r.at(10, recorded(1));
    r.at(10, TEXT);
    r.at(10, Event::Inserted { id: 1, end: InsertEnd::Copied(Code::Elevated) });
    let v = r.m.view();
    assert_eq!((v.phase, v.error, v.notice), (Phase::Error, Some(Code::Elevated), Some(Notice::Copied)));
    // A new recording does not hide the remark at once.
    r.at(10, press(Auto));
    assert_eq!((r.phase(), r.m.view().notice), (Phase::Starting, Some(Notice::Copied)));
}

#[test]
fn an_old_remark_does_not_come_back_after_a_newer_dictation() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, release(Auto));
    r.at(10, recorded(1));
    r.at(10, TEXT);
    r.at(10, Event::Inserted { id: 1, end: InsertEnd::Copied(Code::InsertFailed) });
    r.at(10, press(Auto));
    r.at(400, release(Auto));
    r.at(10, recorded(2));
    r.at(10, Event::Recognized { id: 2, result: Ok(Recognized::Text { cloud: false }) });
    r.at(10, Event::Inserted { id: 2, end: InsertEnd::Done });
    assert_eq!(r.phase(), Phase::Idle);
}

#[test]
fn escape_is_free_while_a_remark_is_shown() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, recorded(1));
    r.at(10, Event::Recognized { id: 1, result: Ok(Recognized::Text { cloud: true }) });
    r.at(10, Event::Polished { id: 1, notice: true });
    let before = r.m.view();
    assert!(r.m.busy());
    r.at(10, Event::Inserted { id: 1, end: InsertEnd::Done });
    assert_eq!(r.m.view(), before, "looks the same");
    assert!(!r.m.busy());
}

#[test]
fn a_repeated_answer_does_nothing() {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, recorded(1));
    assert!(r.at(10, recorded(1)).is_empty());
    r.at(10, TEXT);
    assert!(r.at(10, TEXT).is_empty());
}

/// Random event storms: ids only grow, a forgotten session never gets another effect, one
/// recording at most, and silence always leads back to idle.
#[test]
fn random_storms_keep_the_invariants() {
    let mut seed = 0x2545_F491u32;
    let mut next = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    for _ in 0..300 {
        let mut r = Rig::new();
        let mut gone = std::collections::HashSet::new();
        let mut open = 0u32;
        for _ in 0..200 {
            let id = (r.m.last_id + 1).saturating_sub(next(4)).max(1);
            let mode = [Auto, Hold, Toggle][next(3) as usize];
            let e = match next(16) {
                0..=2 => press(mode),
                3..=5 => release(mode),
                6 => Event::Toggle { cfg: CFG },
                7 => Event::Cancel,
                8 => Event::MicLive { id },
                9 => Event::MicLost { id },
                10 | 11 => Event::Recorded { id, ms: next(3_000) as Ms, silent: next(5) == 0 },
                12 => Event::Recognized { id, result: Ok(Recognized::Text { cloud: next(2) == 0 }) },
                13 => Event::Polished { id, notice: next(2) == 0 },
                14 => Event::Inserted { id, end: InsertEnd::Done },
                _ => Event::Tick,
            };
            for fx in r.at(next(1_500) as Ms, e) {
                let id = match fx {
                    Effect::OpenMic { id, .. } => {
                        assert!(id > open);
                        open = id;
                        id
                    }
                    Effect::Forget { id } | Effect::Done { id } => {
                        assert!(gone.insert(id), "ended twice");
                        continue;
                    }
                    Effect::Prepare { id }
                    | Effect::CloseMic { id }
                    | Effect::Recognize { id }
                    | Effect::Polish { id }
                    | Effect::Restore { id }
                    | Effect::Insert { id } => id,
                };
                assert!(!gone.contains(&id), "{fx:?} after the end of its session");
            }
        }
        for _ in 0..400 {
            r.at(1_000, Event::Tick);
        }
        assert_eq!(r.phase(), Phase::Idle);
    }
}

/// The hook's own measure wins: a lone modifier is reported 120 ms after it went down.
#[test]
fn hold_is_measured_from_the_real_press() {
    let mut r = Rig::new();
    r.at(0, press(Auto));
    r.at(100, Event::MicLive { id: 1 });
    let fx = r.at(130, Event::Release { mode: Auto, held: 350 });
    assert!(fx.contains(&Effect::CloseMic { id: 1 }), "{fx:?}");
}

#[test]
fn done_means_inserted_and_nothing_else() {
    let spoken = || {
        let mut r = Rig::latched(1);
        r.at(2_000, press(Auto));
        r.at(50, recorded(1));
        r.at(200, TEXT);
        assert_eq!((r.phase(), r.m.view().done), (Phase::Inserting, false));
        r
    };
    let mut r = spoken();
    r.at(30, Event::Inserted { id: 1, end: InsertEnd::Done });
    assert_eq!((r.phase(), r.m.view().done), (Phase::Idle, true));
    r.at(10, Event::Cancel); // Escape with nothing to cancel
    assert!(r.m.view().done);
    r.at(2_000, press(Auto));
    assert!(!r.m.view().done);
    r.at(500, Event::Cancel);
    assert_eq!((r.phase(), r.m.view().done), (Phase::Idle, false));

    let mut r = spoken();
    r.at(30, Event::Cancel);
    assert_eq!((r.phase(), r.m.view().done), (Phase::Idle, false), "Escape while inserting");

    let mut r = spoken();
    r.at(30, Event::Inserted { id: 1, end: InsertEnd::Failed(Code::InsertFailed) });
    r.at(10_000, Event::Tick);
    assert_eq!((r.phase(), r.m.view().done), (Phase::Idle, false), "an error was shown instead");
}

#[test]
fn a_kept_recording_goes_through_the_same_steps() {
    let mut r = Rig::latched(1);
    assert_eq!(r.at(2_000, Event::Cancel), [Effect::Forget { id: 1 }]);
    let redo = Event::Redo { cfg: CFG, ms: 2_000 };
    assert_eq!(r.at(500, redo), [Effect::Restore { id: 2 }, Effect::Recognize { id: 2 }]);
    assert_eq!(r.phase(), Phase::Transcribing);
    let text = Event::Recognized { id: 2, result: Ok(Recognized::Text { cloud: false }) };
    assert_eq!(r.at(100, text), [Effect::Insert { id: 2 }]);
    r.at(50, Event::Inserted { id: 2, end: InsertEnd::Done });
    assert!(r.m.view().done);
}

#[test]
fn a_kept_recording_waits_for_its_turn_and_never_for_a_new_one() {
    let redo = Event::Redo { cfg: CFG, ms: 2_000 };
    let mut r = Rig::latched(1);
    assert!(r.at(500, redo).is_empty(), "the microphone is on: the press is ignored");
    r.at(500, press(Auto));
    r.at(100, recorded(1));
    assert_eq!(r.at(10, redo), [Effect::Restore { id: 2 }], "the first text is still being recognised");
    assert_eq!(r.at(10, TEXT), [Effect::Insert { id: 1 }]);
    assert_eq!(r.at(10, Event::Inserted { id: 1, end: InsertEnd::Done }), [Effect::Done { id: 1 }, Effect::Recognize { id: 2 }]);
    let off = Event::Redo { cfg: Cfg { enabled: false, ..CFG }, ms: 2_000 };
    assert!(Rig::new().at(0, off).is_empty());
}

#[test]
fn an_edit_never_inserts_the_spoken_request() {
    let edit = Cfg { edit: true, ..CFG };
    let spoken = || {
        let mut r = Rig::new();
        let fx = r.at(0, Event::Press { mode: Hold, cfg: edit });
        assert_eq!(fx, [Effect::OpenMic { id: 1, edit: true }, Effect::Prepare { id: 1 }]);
        r.at(50, Event::MicLive { id: 1 });
        r.at(1_500, release(Hold));
        r.at(50, recorded(1));
        assert_eq!(r.at(100, Event::Recognized { id: 1, result: Ok(Recognized::Text { cloud: true }) }), [Effect::Polish { id: 1 }]);
        r
    };
    // The model is late.
    let mut r = spoken();
    assert_eq!(r.at(edit.polish_ms, Event::Tick), [Effect::Forget { id: 1 }]);
    assert_eq!(r.m.view().error, Some(Code::EditFailed));
    // The model says no.
    let mut r = spoken();
    assert_eq!(r.at(500, Event::Failed { id: 1, code: Code::BadKey }), [Effect::Forget { id: 1 }]);
    assert_eq!(r.m.view().error, Some(Code::BadKey));
    // The good end.
    let mut r = spoken();
    assert_eq!(r.at(500, Event::Polished { id: 1, notice: false }), [Effect::Insert { id: 1 }]);
    r.at(50, Event::Inserted { id: 1, end: InsertEnd::Done });
    assert!(r.m.view().done);
}

#[test]
fn nothing_selected_ends_the_recording_at_once() {
    let mut r = Rig::new();
    r.at(0, Event::Press { mode: Hold, cfg: Cfg { edit: true, ..CFG } });
    r.at(50, Event::MicLive { id: 1 });
    assert_eq!(r.at(100, Event::Failed { id: 1, code: Code::NoSelection }), [Effect::Forget { id: 1 }]);
    assert_eq!((r.m.recording(), r.m.view().error), (false, Some(Code::NoSelection)));
    assert!(r.at(500, release(Hold)).is_empty());
    // Found out after an accidental press: nobody asks any more.
    let mut r = Rig::new();
    r.at(0, Event::Press { mode: Hold, cfg: Cfg { edit: true, ..CFG } });
    r.at(100, release(Hold));
    r.at(20, Event::Recorded { id: 1, ms: 90, silent: false });
    assert!(r.at(100, Event::Failed { id: 1, code: Code::NoSelection }).is_empty());
    assert_eq!(r.phase(), Phase::Idle);
}

/// Dictation 1 ended with nowhere to put its text.
fn with_card() -> Rig {
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, release(Auto));
    r.at(10, recorded(1));
    r.at(10, TEXT);
    r.at(10, Event::Inserted { id: 1, end: InsertEnd::Shown { ms: 12_000 } });
    assert_eq!((r.phase(), r.m.view().done, r.m.busy()), (Phase::Card, false, false));
    r
}

#[test]
fn a_card_stays_until_it_is_read_copied_or_closed() {
    let mut r = with_card();
    r.at(11_000, Event::Tick);
    assert_eq!(r.phase(), Phase::Card);
    r.at(1_000, Event::Tick);
    assert_eq!((r.phase(), r.m.view().done), (Phase::Idle, false));
    for copied in [true, false] {
        let mut r = with_card();
        r.at(500, Event::CloseCard { taken: copied });
        assert_eq!((r.phase(), r.m.view().done), (Phase::Idle, copied));
        r.at(500, Event::CloseCard { taken: true });
        assert_eq!(r.m.view().done, copied, "a second click means nothing");
    }
}

#[test]
fn the_mouse_holds_a_card() {
    let mut r = with_card();
    r.at(5_000, Event::HoldCard { on: true });
    r.at(60_000, Event::Tick);
    assert_eq!(r.phase(), Phase::Card);
    r.at(0, Event::HoldCard { on: false });
    r.at(LEFT_CARD_MS - 1, Event::Tick);
    assert_eq!(r.phase(), Phase::Card);
    r.at(1, Event::Tick);
    assert_eq!(r.phase(), Phase::Idle);
}

#[test]
fn a_new_dictation_replaces_the_card_and_a_waiting_one_does_not() {
    let mut r = with_card();
    r.at(500, press(Auto));
    r.at(10, release(Auto));
    r.at(10, Event::Cancel);
    assert_eq!(r.phase(), Phase::Idle, "the card was seen");
    // The second dictation was already being spoken when the first one had nowhere to go.
    let mut r = Rig::latched(1);
    r.at(500, press(Auto));
    r.at(10, release(Auto));
    r.at(10, recorded(1));
    r.at(10, press(Auto));
    r.at(400, release(Auto));
    r.at(10, TEXT);
    r.at(10, Event::Inserted { id: 1, end: InsertEnd::Shown { ms: 12_000 } });
    r.at(10, recorded(2));
    r.at(9_000, Event::Tick);
    r.at(9_000, Event::Recognized { id: 2, result: Ok(Recognized::Text { cloud: false }) });
    r.at(10, Event::Inserted { id: 2, end: InsertEnd::Done });
    assert_eq!((r.phase(), r.m.view().id), (Phase::Card, 1));
    r.at(11_000, Event::Tick);
    assert_eq!(r.phase(), Phase::Card);
}
