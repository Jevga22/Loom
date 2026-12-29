#![forbid(unsafe_code)]
use loom_runtime::{
    binary::DecodeProfile,
    document::{Action, ActionOp, Continuation, Document, Handler, HostCall, Instruction, decode},
    host::{Binding, Effect, Kind},
    model::*,
    session::{Event, Input, Session},
};

fn fixture(bytes: &[u8], race: bool) -> Document<'_> {
    let mut doc = decode(bytes, DecodeProfile::Bundled).unwrap();
    let p = &mut doc.program;
    p.instructions = vec![Instruction::Slot(SlotId(0)), Instruction::Local(0)];
    p.expressions = vec![
        TableRange { start: 0, count: 1 },
        TableRange { start: 1, count: 1 },
    ];
    p.branches = (0..2)
        .map(|_| HostCall {
            function: 0,
            arguments: TableRange::default(),
        })
        .collect();
    let site = Continuation {
        timeout: None,
        result_local: Some(0),
        resume: Some(ActionId(1)),
        error_local: Some(0),
        on_error: Some(ActionId(1)),
    };
    p.operations = vec![
        ActionOp::AwaitGroup(race, TableRange { start: 0, count: 2 }, site),
        ActionOp::Set(SlotId(0), ExprId(1)),
    ];
    p.actions = (0..2)
        .map(|i| Action {
            ops: TableRange { start: i, count: 1 },
            exclusive: i == 0,
        })
        .collect();
    doc.handlers = vec![Handler {
        name: doc.slots[0].name,
        parameters: 0,
        action: ActionId(0),
    }];
    doc
}

#[test]
fn exclusive_groups_preserve_order_cancel_losers_and_ignore_late_replies() {
    let hex = "4c4f4f4d0400030001730c746578742e6d65617375726500010105000102010301000d00010901010001030001000100000000000700";
    let bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    let binding = Binding {
        name: "text.measure",
        kind: Kind::Async,
        access: Trust::App,
        min_arguments: 0,
        max_arguments: 0,
        replies: &[],
    };
    for race in [false, true] {
        let mut s =
            Session::open_with_host(fixture(&bytes, race), Trust::App, &[], &[binding]).unwrap();
        s.step(&[Event::Handler("s", &[]), Event::Handler("s", &[])])
            .unwrap();
        assert!(matches!(
            s.effects(),
            [
                Effect::Await {
                    request: 1,
                    branch: 0,
                    ..
                },
                Effect::Await {
                    request: 1,
                    branch: 1,
                    ..
                }
            ]
        ));
        s.step(&[Event::Reply {
            request: 1,
            branch: 1,
            answer: Ok(Input::Int(22)),
        }])
        .unwrap();
        if race {
            assert!(matches!(
                s.effects(),
                [Effect::CancelAwait {
                    request: 1,
                    branch: 0
                }]
            ));
        }
        s.step(&[Event::Reply {
            request: 1,
            branch: 0,
            answer: Ok(Input::Int(11)),
        }])
        .unwrap();
        assert_eq!(
            s.values().text(s.state()[0]).unwrap(),
            if race { "22" } else { "[11, 22]" }
        );
        s.step(&[Event::Handler("s", &[]), Event::Clock(60.0)])
            .unwrap();
        assert_eq!(s.values().text(s.state()[0]).unwrap(), "timeout");
        assert!(matches!(
            s.effects().last(),
            Some(Effect::CancelAwait {
                request: 2,
                branch: 1
            })
        ));
        s.set_default_await_timeout(2.0).unwrap();
        assert!(s.set_default_await_timeout(f64::NAN).is_err());
        s.step(&[Event::Handler("s", &[])]).unwrap();
        assert_eq!(s.next_deadline(), Some(62.0));
        s.step(&[Event::Clock(62.0)]).unwrap();
        assert_eq!(s.next_deadline(), None);
        assert!(matches!(s.effects().last(), Some(Effect::CancelAwait { request: 3, branch: 1 })));
    }
}

fn bytes_with_strings(strings: &[&str]) -> Vec<u8> {
    let tail_hex = "00010105000102010301000d00010901010001030001000100000000000700";
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"LOOM");
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.push(strings.len() as u8);
    for s in strings {
        bytes.push(s.len() as u8);
        bytes.extend_from_slice(s.as_bytes());
    }
    for i in (0..tail_hex.len()).step_by(2) {
        bytes.push(u8::from_str_radix(&tail_hex[i..i + 2], 16).unwrap());
    }
    bytes
}

fn cancel_fixture(bytes: &[u8], race: bool) -> Document<'_> {
    let mut doc = decode(bytes, DecodeProfile::Bundled).unwrap();
    doc.functions = vec![StringId(2), StringId(3)];
    let p = &mut doc.program;
    p.instructions = vec![Instruction::Slot(SlotId(0)), Instruction::Local(0)];
    p.expressions = vec![
        TableRange { start: 0, count: 1 },
        TableRange { start: 1, count: 1 },
    ];
    p.branches = (0..2)
        .map(|_| HostCall {
            function: 0,
            arguments: TableRange::default(),
        })
        .collect();
    let site = Continuation {
        timeout: None,
        result_local: Some(0),
        resume: Some(ActionId(1)),
        error_local: Some(0),
        on_error: Some(ActionId(1)),
    };
    let cancel_call = || HostCall {
        function: 1,
        arguments: TableRange::default(),
    };
    let fetch_call = HostCall {
        function: 0,
        arguments: TableRange::default(),
    };
    p.operations = vec![
        ActionOp::AwaitGroup(race, TableRange { start: 0, count: 2 }, site),
        ActionOp::Set(SlotId(0), ExprId(1)),
        ActionOp::Host(cancel_call()),
        ActionOp::Host(cancel_call()),
        ActionOp::AwaitHost(fetch_call, site),
    ];
    p.actions = vec![
        Action {
            ops: TableRange { start: 0, count: 1 },
            exclusive: false,
        },
        Action {
            ops: TableRange { start: 1, count: 1 },
            exclusive: false,
        },
        Action {
            ops: TableRange { start: 2, count: 1 },
            exclusive: false,
        },
        Action {
            ops: TableRange { start: 3, count: 2 },
            exclusive: true,
        },
    ];
    doc.handlers = vec![
        Handler {
            name: StringId(1),
            parameters: 0,
            action: ActionId(0),
        },
        Handler {
            name: StringId(4),
            parameters: 0,
            action: ActionId(2),
        },
        Handler {
            name: StringId(5),
            parameters: 0,
            action: ActionId(3),
        },
    ];
    doc
}

#[test]
fn time_cancel_awaits_works_standalone_and_cancels_pending_groups_and_ignores_late_events() {
    let bytes = bytes_with_strings(&["", "s", "text.measure", "time.cancelAwaits", "c", "e"]);
    let mut standalone_doc = decode(&bytes, DecodeProfile::Bundled).unwrap();
    standalone_doc.functions = vec![StringId(3)];
    standalone_doc.program.instructions = vec![Instruction::Slot(SlotId(0))];
    standalone_doc.program.expressions = vec![TableRange { start: 0, count: 1 }];
    standalone_doc.program.operations = vec![ActionOp::Host(HostCall {
        function: 0,
        arguments: TableRange::default(),
    })];
    standalone_doc.program.actions = vec![Action {
        ops: TableRange { start: 0, count: 1 },
        exclusive: false,
    }];
    standalone_doc.handlers = vec![Handler {
        name: StringId(4),
        parameters: 0,
        action: ActionId(0),
    }];
    let mut standalone = Session::open(standalone_doc, Trust::App).unwrap();
    standalone.step(&[Event::Handler("c", &[])]).unwrap();
    assert!(matches!(
        standalone.effects(),
        [Effect::Action {
            function: 0,
            args,
            ..
        }] if args.is_empty()
    ));

    let binding = Binding {
        name: "text.measure",
        kind: Kind::Async,
        access: Trust::App,
        min_arguments: 0,
        max_arguments: 0,
        replies: &[],
    };
    for race in [false, true] {
        let mut s = Session::open_with_host(
            cancel_fixture(&bytes, race),
            Trust::App,
            &[],
            &[binding],
        )
        .unwrap();
        s.step(&[Event::Handler("s", &[]), Event::Handler("s", &[])])
            .unwrap();
        let initial = s.values().text(s.state()[0]).unwrap();
        s.step(&[Event::Handler("c", &[])]).unwrap();
        assert!(matches!(
            s.effects(),
            [
                Effect::CancelAwait {
                    request: 1,
                    branch: 0
                },
                Effect::CancelAwait {
                    request: 1,
                    branch: 1
                },
                Effect::CancelAwait {
                    request: 2,
                    branch: 0
                },
                Effect::CancelAwait {
                    request: 2,
                    branch: 1
                },
                Effect::Action {
                    function: 1,
                    args,
                    ..
                }
            ] if args.is_empty()
        ));
        s.step(&[
            Event::Reply {
                request: 1,
                branch: 0,
                answer: Ok(Input::Int(11)),
            },
            Event::Reply {
                request: 1,
                branch: 1,
                answer: Ok(Input::Int(22)),
            },
            Event::Reply {
                request: 2,
                branch: 0,
                answer: Ok(Input::Int(33)),
            },
            Event::Clock(60.0),
        ])
        .unwrap();
        assert_eq!(s.values().text(s.state()[0]).unwrap(), initial);
    }
}

#[test]
fn time_cancel_awaits_inside_exclusive_handler_preserves_its_own_lock() {
    let bytes = bytes_with_strings(&["", "s", "text.measure", "time.cancelAwaits", "c", "e"]);
    let binding = Binding {
        name: "text.measure",
        kind: Kind::Async,
        access: Trust::App,
        min_arguments: 0,
        max_arguments: 0,
        replies: &[],
    };
    let mut s = Session::open_with_host(cancel_fixture(&bytes, false), Trust::App, &[], &[binding])
        .unwrap();
    s.step(&[Event::Handler("s", &[])]).unwrap();
    s.step(&[Event::Handler("e", &[]), Event::Handler("e", &[])])
        .unwrap();
    assert!(matches!(
        s.effects(),
        [
            Effect::CancelAwait {
                request: 1,
                branch: 0
            },
            Effect::CancelAwait {
                request: 1,
                branch: 1
            },
            Effect::Action {
                function: 1,
                args,
                ..
            },
            Effect::Await {
                request: 2,
                branch: 0,
                ..
            }
        ] if args.is_empty()
    ));
    s.step(&[Event::Reply {
        request: 2,
        branch: 0,
        answer: Ok(Input::Int(77)),
    }])
    .unwrap();
    assert_eq!(s.values().text(s.state()[0]).unwrap(), "77");
    s.step(&[Event::Handler("e", &[])]).unwrap();
    assert!(matches!(
        s.effects(),
        [
            Effect::Action {
                function: 1,
                args,
                ..
            },
            Effect::Await {
                request: 3,
                branch: 0,
                ..
            }
        ] if args.is_empty()
    ));
}

const EMITTED: &str = include_str!("fixtures/emitted-waits.txt");

#[test]
fn a_handler_called_by_a_button_waits_on_its_own() {
    let hex = EMITTED.trim();
    let bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    let binding = Binding {
        name: "time.sleep",
        kind: Kind::Async,
        access: Trust::App,
        min_arguments: 1,
        max_arguments: 1,
        replies: &[],
    };
    let press = |s: &mut Session<'_>, button: usize| {
        let tapped = |i: &loom_runtime::session::Instance| {
            let properties = i.properties.slice(s.properties()).unwrap();
            properties.iter().any(|p| p.key == 35 && p.action.is_some())
        };
        let mut buttons = (0..).zip(s.instances()).filter(|(_, i)| tapped(i));
        let instance = buttons.nth(button).unwrap().0;
        s.step(&[Event::Activate { instance, property: 35 }]).unwrap();
        s.effects().len()
    };
    let answer = |s: &mut Session<'_>, request| {
        s.step(&[Event::Reply { request, branch: 0, answer: Ok(Input::Null) }]).unwrap();
    };
    let counts = |s: &Session<'_>| [0, 1, 2].map(|slot| s.values().text(s.state()[slot]).unwrap());
    let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let mut s = Session::open_with_host(document, Trust::App, &[], &[binding]).unwrap();

    assert_eq!([0, 1, 0].map(|button| press(&mut s, button)), [1, 0, 0]);
    assert_eq!(counts(&s), ["1", "0", "0"]);
    answer(&mut s, 1);
    assert_eq!(press(&mut s, 1), 1);
    assert_eq!(counts(&s), ["2", "0", "0"]);

    assert_eq!([2, 2].map(|button| press(&mut s, button)), [1, 1]);
    assert_eq!(counts(&s), ["2", "2", "0"]);

    assert_eq!([3, 4, 3, 4].map(|button| press(&mut s, button)), [2, 1, 0, 0]);
    assert_eq!(counts(&s), ["2", "2", "2"]);
    answer(&mut s, 5);
    assert_eq!(press(&mut s, 3), 0);
    answer(&mut s, 6);
    assert_eq!(press(&mut s, 3), 2);
    assert_eq!(counts(&s), ["2", "2", "3"]);
}
