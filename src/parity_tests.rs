use crate::{
    device_features::{DksAction, HoldClick, Pair},
    keyboard::Keyboard,
    macros::Step,
};

#[test]
#[ignore = "Usa um MAD68 HE RGB real e restaura os valores de teste ao terminar."]
fn roundtrip_device_editors() {
    let board = Keyboard::connect().unwrap();

    let code = board.read_keycode(3, 59).unwrap();
    let changed = board.remap(3, 59, 0x45);
    let restored = board.remap(3, 59, code);
    assert!(restored.is_ok(), "Falha ao restaurar tecla: {restored:?}");
    assert!(changed.is_ok(), "Falha no remapeamento: {changed:?}");

    let color = board.read_key_light(17).unwrap();
    let changed = board
        .paint_keys(&[17], [5, 13, 25])
        .and_then(|()| board.read_key_light(17));
    let restored = board.write_key_light(17, color);
    assert!(
        matches!(restored, Ok(actual) if actual == color),
        "Falha ao restaurar RGB: {restored:?}"
    );
    assert!(
        matches!(changed, Ok([0, 1, 3])),
        "Resposta ao pintar: {changed:?}"
    );

    let zones = board.read_options().unwrap().dead_zone;
    let changed = board.set_dead_zones([3, 4]);
    let restored = board.set_dead_zones(zones);
    assert!(restored.is_ok(), "Falha ao restaurar zonas: {restored:?}");
    assert!(changed.is_ok(), "Falha nas zonas mortas: {changed:?}");

    let macros = board.read_macros().unwrap();
    let slot = macros.len() - 1;
    let steps = [Step::Tap(0x04), Step::Wait(20)];
    let changed = board.save_macro(slot, &steps);
    let restored = board.save_macro(slot, &macros[slot]);
    assert!(restored.is_ok(), "Falha ao restaurar macro: {restored:?}");
    assert!(changed.is_ok(), "Falha na macro: {changed:?}");

    let dks = board.read_dks(19).unwrap();
    let changed = board.write_dks(19, [DksAction { events: 1, key: 4 }; 4]);
    let restored = board.write_dks(19, dks);
    assert!(restored.is_ok(), "Falha ao restaurar DKS: {restored:?}");
    assert!(changed.is_ok(), "Falha em DKS: {changed:?}");

    let pair_slot = 19;
    let initial_pair = board.read_pair(pair_slot).unwrap();
    assert_eq!(
        initial_pair.mode, 0,
        "A sondagem precisa de um slot RS livre"
    );
    let first = 44;
    let second = 59;
    let old_first = board.read_key(first).unwrap();
    let old_second = board.read_key(second).unwrap();
    let test_pair = Pair {
        mode: 1,
        id: pair_slot,
        threshold: 30,
        first,
        second,
        layer: 0,
        rapid: 1,
        ..initial_pair
    };
    let changed = board.write_pair(pair_slot, test_pair);
    let pair_restored = board.write_pair(pair_slot, initial_pair);
    let first_restored = board.apply_key(first, old_first);
    let second_restored = board.apply_key(second, old_second);
    assert!(pair_restored.is_ok(), "Falha ao restaurar slot de par");
    assert!(
        first_restored.is_ok() && second_restored.is_ok(),
        "Falha ao restaurar atuação do par"
    );
    assert!(
        changed.is_ok(),
        "Falha ao associar o par: {:?}",
        changed.err()
    );

    for (slot, action) in [
        (
            19,
            HoldClick {
                tap: 4,
                hold: 5,
                delay: 250,
            },
        ),
        (
            39,
            HoldClick {
                tap: 4,
                hold: 0,
                delay: 200,
            },
        ),
    ] {
        let initial = board.read_hold_click(slot).unwrap();
        let changed = board.write_hold_click(slot, action);
        let restored = board.write_hold_click(slot, initial);
        assert!(
            restored.is_ok(),
            "Falha ao restaurar slot {slot}: {restored:?}"
        );
        assert!(changed.is_ok(), "Falha no slot {slot}: {changed:?}");
    }
}
