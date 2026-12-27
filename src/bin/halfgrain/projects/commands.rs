use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveMode {
    Current,
    Embedded,
    Linked,
}

#[derive(Clone, Copy)]
pub(crate) enum Command {
    Open,
    Save(SaveMode),
    Export,
    Edit(EditAction),
    View(ViewAction),
    #[cfg(target_os = "macos")]
    Quit,
}

#[derive(Clone, Copy)]
pub(crate) enum EditAction {
    History(Step),
    Capture,
    #[cfg(any(target_os = "macos", test))]
    Invert,
}

#[derive(Clone, Copy)]
pub(crate) enum ViewAction {
    Fit,
    ActualSize,
    Timeline,
    Library,
    Tooltips,
}

#[cfg(target_os = "macos")]
type Menu = (
    &'static str,
    &'static [(&'static str, &'static str, Command)],
);

#[cfg(target_os = "macos")]
pub(super) const MENUS: &[Menu] = &[
    (
        "File",
        &[
            ("open", "Open…", Command::Open),
            ("save", "Save Project", Command::Save(SaveMode::Current)),
            ("saveas", "Save As…", Command::Save(SaveMode::Embedded)),
            ("export", "Export…", Command::Export),
        ],
    ),
    (
        "Edit",
        &[
            (
                "undo",
                "Undo",
                Command::Edit(EditAction::History(Step::Back)),
            ),
            (
                "redo",
                "Redo",
                Command::Edit(EditAction::History(Step::Forward)),
            ),
        ],
    ),
    (
        "Image",
        &[
            ("invert", "Invert", Command::Edit(EditAction::Invert)),
            (
                "capture",
                "Capture Variation",
                Command::Edit(EditAction::Capture),
            ),
        ],
    ),
    (
        "View",
        &[
            ("fit", "Fit Canvas", Command::View(ViewAction::Fit)),
            ("library", "Library…", Command::View(ViewAction::Library)),
            (
                "timeline",
                "Toggle Timeline",
                Command::View(ViewAction::Timeline),
            ),
        ],
    ),
];

impl App {
    pub(crate) fn commands_blocked(&self) -> bool {
        self.workspace.styles.is_some()
            || self.palettes.adjustment.is_some()
            || self.export_open
            || self.studio.player.render_open
            || !self.studio.imports.is_empty()
    }

    #[cfg(target_os = "macos")]
    pub(super) fn menu_command(&mut self, ctx: &egui::Context, id: &str) {
        let command = match id {
            "quit" => Command::Quit,
            "tooltips" => Command::View(ViewAction::Tooltips),
            _ => {
                let Some((_, _, cmd)) = MENUS
                    .iter()
                    .flat_map(|(_, items)| *items)
                    .find(|(key, _, _)| *key == id)
                else {
                    return;
                };
                *cmd
            }
        };
        self.dispatch(ctx, command);
        if self.commands_blocked()
            && matches!(command, Command::View(ViewAction::Tooltips))
            && let Some(item) = &self.studio.tooltip_item
        {
            item.set_checked(self.show_tooltips);
        }
    }

    pub(crate) fn dispatch(&mut self, ctx: &egui::Context, command: Command) {
        if self.commands_blocked() {
            return;
        }
        match command {
            Command::Open => self.open_images(),
            Command::Save(mode) => {
                self.studio.pending_save = self.doc().map(|doc| (doc.id, mode));
            }
            Command::Edit(action) => self.edit_action(action),
            Command::Export => self.export_open = self.doc().is_some(),
            #[cfg(target_os = "macos")]
            Command::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Command::View(action) => self.view_action(ctx, action),
        }
    }

    fn edit_action(&mut self, action: EditAction) {
        match action {
            EditAction::Capture => {
                if self.capture_current().is_none() {
                    self.status =
                        "Select a variation key or turn on Bypass animation to capture one look."
                            .into();
                }
            }
            EditAction::History(step) => self.history = Some(step),
            #[cfg(any(target_os = "macos", test))]
            EditAction::Invert => {
                self.store.active.params.invert = !self.store.active.params.invert
            }
        }
    }

    fn view_action(&mut self, ctx: &egui::Context, action: ViewAction) {
        match action {
            ViewAction::Fit => self.fit_canvas(),
            ViewAction::ActualSize => self.actual_size(ctx),
            ViewAction::Library => {
                if self.doc().is_some() {
                    self.studio.player.playing = false;
                    self.workspace.styles = Some(styles::Styles::new(self));
                }
            }
            ViewAction::Timeline => {
                self.workspace.timeline_open = !self.studio.player.open;
                if self.workspace.timeline_open {
                    let start = self.doc().map_or(0, |d| d.book.timeline.start_frame);
                    self.studio.player.seek(start);
                    self.request_preview();
                } else {
                    self.hide_timeline();
                }
            }
            ViewAction::Tooltips => {
                self.show_tooltips = !self.show_tooltips;
                design::tooltips(ctx, self.show_tooltips);
                #[cfg(target_os = "macos")]
                if let Some(item) = &self.studio.tooltip_item {
                    item.set_checked(self.show_tooltips);
                }
            }
        }
    }
}
