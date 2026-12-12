use super::*;

#[test]
fn vision_keeps_only_the_players_own_recent_observations() {
    let game = crate::template::create("topdown", 1).unwrap();
    let current = Simulation::new(&game).snapshot();
    let history: Vec<_> = (0..9).map(|i| json!({"attempt":i})).collect();
    let vision = observation(Mode::Vision, &game, &current, &history);
    assert_eq!(vision, json!({"mode":"vision","recent":history[4..]}));
    let hybrid = observation(Mode::Hybrid, &game, &current, &history);
    assert!(hybrid["state"]["actors"].as_array().unwrap().len() > 1);
    assert!(hybrid["state"].get("replay").is_none());
}

#[test]
fn live_input_is_bounded_and_cannot_reset_the_world_or_address_hidden_buttons() {
    let valid = |mode, steps: Value| {
        let decision: Decision =
            serde_json::from_value(json!({"observation":"playing","steps":steps})).unwrap();
        decision.validate(mode).is_ok()
    };
    let named = json!([{"ticks":1,"input":{"button":"start"}}]);
    assert!(valid(Mode::State, named.clone()));
    assert!(!valid(Mode::Vision, named));
    assert!(valid(Mode::Vision, json!([{"ticks":1,"click":[0.5,0.75]}])));
    for actions in [
        json!([]),
        json!([{"ticks":0,"input":{}}]),
        json!([{"ticks":240,"input":{}},{"ticks":1,"input":{}}]),
        json!([{"ticks":1,"input":{"retry":true}}]),
        json!([{"ticks":1,"input":{"x":1.1}}]),
        json!([{"ticks":1,"input":{"button":"retry"}}]),
        json!([{"ticks":1,"click":[1.1,0.7]}]),
        json!([{"ticks":1,"click":[0.4,0.7],"input":{}}]),
        json!([{"ticks":2,"click":[0.4,0.7]}]),
        json!([{"ticks":1}]),
    ] {
        assert!(!valid(Mode::Hybrid, actions.clone()), "{actions}");
    }
    let hidden: Move =
        serde_json::from_value(json!({"ticks":1,"input":{"button":"unknown"}})).unwrap();
    let game = crate::template::create("topdown", 1).unwrap();
    let frame = Simulation::new(&game).snapshot();
    assert!(controls(&game, &frame, &hidden).is_err());
}
