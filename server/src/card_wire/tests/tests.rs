use super::*;

#[test]
fn registration_uses_instance_baseline_and_absolute_cost_override() {
    let card = json!({"id":101,"kind":"spell","cost":2.0,"available":true});
    let make = |card: Value| json!({"result":null,"players":[{"id":1,"health":100,"effects":{"block_cast":false}}],"private":{"hand":[card],"preview":null,"companion":null,"mana":10.0,"casting":false,"companion_ready":false}});
    let mut encoder = CardWire::default();
    let costs = BTreeMap::from([(101, 4.0)]);
    let mut first = make(card.clone());
    encoder.encode(&mut first, 1, 1, &costs).unwrap();
    assert_eq!(first["private"]["card_registrations"][0]["cost"], 4.0);
    assert_eq!(first["private"]["card_overrides"]["101"]["cost"], 2.0);
    encoder.acknowledge(1);
    let mut normal = make(json!({"id":101,"kind":"spell","cost":4.0,"available":true}));
    encoder.encode(&mut normal, 2, 1, &costs).unwrap();
    assert!(normal["private"].get("card_registrations").is_none());
    assert!(normal["private"].get("card_overrides").is_none());
}

#[test]
fn echo_flag_and_cost_are_absolute_overrides_after_registration() {
    let make = |enhanced, cost| json!({"result":null,"players":[{"id":1,"health":100,"effects":{"block_cast":false}}],"private":{"hand":[{"id":101,"kind":"spell","cost":cost,"available":true,"expensive_spell_caster":enhanced}],"preview":null,"companion":null,"mana":10.0,"casting":false,"companion_ready":false}});
    let mut encoder = CardWire::default();
    let mut first = make(false, 4.0);
    encoder.encode(&mut first, 1, 1, &BTreeMap::new()).unwrap();
    encoder.acknowledge(1);
    let mut buffed = make(true, 2.0);
    encoder.encode(&mut buffed, 2, 1, &BTreeMap::new()).unwrap();
    assert_eq!(
        buffed["private"]["card_overrides"]["101"]["expensive_spell_caster"],
        true
    );
    assert_eq!(buffed["private"]["card_overrides"]["101"]["cost"], 2.0);
    let mut reset = make(false, 4.0);
    encoder.encode(&mut reset, 3, 1, &BTreeMap::new()).unwrap();
    assert!(reset["private"].get("card_overrides").is_none());
}

#[test]
fn red_upgrade_remains_absolute_after_registration_and_snapshot_skip() {
    let make = |enhanced| json!({"result":null,"players":[{"id":1,"health":100,"effects":{"block_cast":false}}],"private":{"hand":[{"id":101,"kind":"spell","cost":4.0,"available":true,"red_upgraded":enhanced}],"preview":null,"companion":null,"mana":10.0,"casting":false,"companion_ready":false}});
    let mut wire = CardWire::default();
    let mut first = make(false);
    wire.encode(&mut first, 1, 1, &BTreeMap::new()).unwrap();
    wire.acknowledge(1);
    let mut later = make(true);
    wire.encode(&mut later, 3, 1, &BTreeMap::new()).unwrap();
    assert_eq!(
        later["private"]["card_overrides"]["101"]["red_upgraded"],
        true
    );
    let mut again = make(true);
    wire.encode(&mut again, 4, 1, &BTreeMap::new()).unwrap();
    assert_eq!(
        again["private"]["card_overrides"]["101"]["red_upgraded"],
        true
    );
}

#[test]
fn effect_registration_follows_ack_and_keeps_absolute_identity() {
    let mut encoder = CardWire::default();
    encoder.set_effect_dictionary(true);
    let mut card = json!({"id":101,"kind":"spell_copy","cost":4.0,"available":true,"effect_kind":"disarming","effect_level":18,"display_name":"复制·除武","target_mode":"point","friendly_target_range":null,"preview_type":"strip","preview_radius":null,"preview_width":20,"spell_copier_copyable":true});
    let make = |card: Value| json!({"result":null,"players":[{"id":1,"health":100,"effects":{"block_cast":false}}],"private":{"hand":[card],"preview":null,"companion":null,"mana":10.0,"casting":false,"companion_ready":false}});
    let costs = BTreeMap::from([(101, 4.0)]);
    let mut first = make(card.clone());
    encoder.encode(&mut first, 1, 1, &costs).unwrap();
    assert_eq!(
        first["private"]["card_effect_registrations"][0]["kind"],
        "disarming"
    );
    let mut repeated = make(card.clone());
    encoder.encode(&mut repeated, 2, 1, &costs).unwrap();
    assert!(repeated["private"]
        .get("card_effect_registrations")
        .is_some());
    encoder.acknowledge(2);
    card["effect_level"] = json!(19);
    let mut stable = make(card);
    encoder.encode(&mut stable, 3, 1, &costs).unwrap();
    assert!(stable["private"].get("card_effect_registrations").is_none());
    let changed = &stable["private"]["card_overrides"]["101"];
    assert_eq!(changed["effect_ref"], "disarming");
    assert_eq!(changed["effect_level"], 19);
    assert!(changed.get("spell_copier_copyable").is_none());
    assert!(changed.get("display_name").is_none());
    let mut alternate = make(
        json!({"id":101,"kind":"spell_copy","cost":4.0,"available":true,"effect_kind":"disarming","effect_level":18,"display_name":"复制·不同配置","target_mode":"point","friendly_target_range":null,"preview_type":"strip","preview_radius":null,"preview_width":21,"spell_copier_copyable":false}),
    );
    encoder.encode(&mut alternate, 4, 1, &costs).unwrap();
    let patch = &alternate["private"]["card_overrides"]["101"];
    assert!(patch.get("effect_ref").is_none());
    assert_eq!(patch["display_name"], "复制·不同配置");
    assert_eq!(patch["preview_width"], 21);
}

#[test]
fn successive_new_instances_are_repeated_until_their_own_ack() {
    let mut encoder = CardWire::default();
    let card = |id| json!({"id":id,"kind":"spell","cost":2.0,"available":true});
    let make = |hand: Value| json!({"result":null,"players":[{"id":1,"health":100,"effects":{"block_cast":false}}],"private":{"hand":hand,"preview":null,"companion":null,"mana":10.0,"casting":false,"companion_ready":false}});
    let costs = BTreeMap::new();
    let mut a = make(json!([card(101)]));
    encoder.encode(&mut a, 1, 1, &costs).unwrap();
    let mut b = make(json!([card(101), card(102)]));
    encoder.encode(&mut b, 2, 1, &costs).unwrap();
    encoder.acknowledge(1);
    let mut c = make(json!([card(102), card(103)]));
    encoder.encode(&mut c, 3, 1, &costs).unwrap();
    assert_eq!(
        c["private"]["card_registrations"].as_array().unwrap().len(),
        2
    );
    encoder.acknowledge(2);
    let mut d = make(json!([card(102), card(103)]));
    encoder.encode(&mut d, 4, 1, &costs).unwrap();
    let regs = d["private"]["card_registrations"].as_array().unwrap();
    assert_eq!(regs.len(), 1);
    assert_eq!(regs[0]["id"], 103);
}

#[test]
fn placement_geometry_is_deduplicated_acknowledged_and_absolute() {
    let geometry = |range, radius| json!({"effect_id":"troll","category":"summon","max_cast_distance":range,"target_range":null,"current_half_only":false,"parameters":{"radius":radius}});
    let card = |id, placement: Option<Value>| {
        let mut value = json!({"id":id,"kind":"troll","cost":5.0,"available":true});
        if let Some(placement) = placement {
            value["placement"] = placement;
        }
        value
    };
    let make = |hand: Value| json!({"result":null,"players":[{"id":1,"health":100,"effects":{"block_cast":false}}],"private":{"hand":hand,"preview":null,"companion":null,"mana":10.0,"casting":false,"companion_ready":false}});
    let mut wire = CardWire::default();
    let mut first = make(json!([
        card(101, Some(geometry(30, 10))),
        card(102, Some(geometry(30, 10)))
    ]));
    wire.encode(&mut first, 1, 1, &BTreeMap::new()).unwrap();
    assert_eq!(
        first["private"]["placement_registrations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let first_ref = first["private"]["placement_registrations"][0]["id"]
        .as_u64()
        .unwrap();
    assert_eq!(
        first["private"]["card_registrations"][0]["placement_ref"],
        first_ref
    );
    let mut repeat = make(json!([card(101, Some(geometry(30, 10)))]));
    wire.encode(&mut repeat, 2, 1, &BTreeMap::new()).unwrap();
    assert!(repeat["private"].get("placement_registrations").is_some());
    wire.acknowledge(2);
    let mut stable = make(json!([card(101, Some(geometry(30, 10)))]));
    wire.encode(&mut stable, 3, 1, &BTreeMap::new()).unwrap();
    assert!(stable["private"].get("placement_registrations").is_none());
    assert!(stable["private"].get("card_overrides").is_none());
    let mut changed = make(json!([card(101, Some(geometry(60, 12)))]));
    wire.encode(&mut changed, 4, 1, &BTreeMap::new()).unwrap();
    let changed_ref = changed["private"]["placement_registrations"][0]["id"]
        .as_u64()
        .unwrap();
    assert_ne!(first_ref, changed_ref);
    assert_eq!(
        changed["private"]["card_overrides"]["101"]["placement_ref"],
        changed_ref
    );
    wire.acknowledge(4);
    let mut later = make(json!([card(101, Some(geometry(60, 12)))]));
    wire.encode(&mut later, 6, 1, &BTreeMap::new()).unwrap();
    assert!(later["private"].get("placement_registrations").is_none());
    assert_eq!(
        later["private"]["card_overrides"]["101"]["placement_ref"],
        changed_ref
    );
    let mut cleared = make(json!([card(101, None)]));
    wire.encode(&mut cleared, 7, 1, &BTreeMap::new()).unwrap();
    assert!(cleared["private"]["card_overrides"]["101"]["placement_ref"].is_null());
    let mut restored = make(json!([card(101, Some(geometry(30, 10)))]));
    wire.encode(&mut restored, 8, 1, &BTreeMap::new()).unwrap();
    assert!(restored["private"].get("card_overrides").is_none());
}
