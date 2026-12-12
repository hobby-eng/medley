//! Display-only unit conversion; Core owns capacity arithmetic.
use super::*;

pub(super) fn units(bytes: usize, unit: i32) -> String {
    match unit {
        0 => format!("{} bit", (bytes as u128) * 8),
        1 => format!("{bytes} B"),
        2 => format!("{:.2} kB", bytes as f64 / 1_000.0),
        3 => format!("{:.3} MB", bytes as f64 / 1_000_000.0),
        4 => format!("{:.2} KiB", bytes as f64 / 1024.0),
        5 => format!("{:.3} MiB", bytes as f64 / 1_048_576.0),
        _ => "—".into(),
    }
}
pub(super) fn show_capacity(ui: &Main, state: &State) {
    let value = |capacity, index| {
        (ui.get_tab() == 0)
            .then_some(capacity)
            .flatten()
            .map(|(total, used)| {
                units(
                    match index {
                        0 => total,
                        1 => used,
                        _ => total.saturating_sub(used),
                    },
                    ui.get_capacity_unit(),
                )
            })
            .unwrap_or_else(|| "—".into())
            .into()
    };
    ui.set_secret_overflow(
        ui.get_tab() == 0 && state.capacity.is_some_and(|(total, used)| used > total),
    );
    ui.set_outer_overflow(
        ui.get_tab() == 0
            && state
                .outer_capacity
                .is_some_and(|(total, used)| used > total),
    );
    ui.set_capacity_total(value(state.capacity, 0));
    ui.set_capacity_used(value(state.capacity, 1));
    ui.set_capacity_free(value(state.capacity, 2));
    ui.set_outer_capacity_total(value(state.outer_capacity, 0));
    ui.set_outer_capacity_used(value(state.outer_capacity, 1));
    ui.set_outer_capacity_free(value(state.outer_capacity, 2));
}
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<State>>) {
    let (weak, changed) = (ui.as_weak(), Rc::clone(state));
    ui.on_switch_tab(move |tab| {
        if let Some(ui) = weak.upgrade() {
            switch_tab(&ui, &mut changed.borrow_mut(), tab);
        }
    });
    let (weak, state) = (ui.as_weak(), Rc::clone(state));
    ui.on_units_changed(move || {
        if let Some(ui) = weak.upgrade() {
            let mut state = state.borrow_mut();
            show_rows(&ui, &state);
            show_capacity(&ui, &state);
            show_photo_passport(&ui, &mut state);
        }
    });
}
/// A new operation never inherits the previous operation's carrier set or late imports.
pub(super) fn switch_tab(ui: &Main, state: &mut State, tab: i32) {
    if ui.get_busy() || !(0..=1).contains(&tab) || ui.get_tab() == tab {
        return;
    }
    ui.invoke_hide_operation_error();
    ui.set_tab(tab);
    state.load_epoch = state.load_epoch.wrapping_add(1);
    ui.set_session_epoch(ui.get_session_epoch().wrapping_add(1));
    state.photos.clear();
    state.pending.clear();
    state.answer = None;
    state.asked = None;
    state.report = None;
    state.pending_output = None;
    state.output = None;
    ui.set_output_label("Save to…".into());
    ui.set_selected(-1);
    ui.set_preview(Image::default());
    ui.set_preview_caption("".into());
    ui.set_photo_cells(ModelRc::new(VecModel::default()));
    ui.set_toast("".into());
    ui.set_spread(1);
    ui.set_threshold(2);
    refresh(ui, state, true);
    ui.set_capacity_note("".into());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_binary_and_bit_units_are_distinct() {
        assert_eq!(units(1024, 0), "8192 bit");
        assert_eq!(units(1024, 1), "1024 B");
        assert_eq!(units(1024, 2), "1.02 kB");
        assert_eq!(units(1024, 4), "1.00 KiB");
    }
}
