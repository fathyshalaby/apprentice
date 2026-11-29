//! Explicit exports of an approved skill: its folder, its `SKILL.md`, and
//! the provenance Hex kept when the lesson became a draft. Nothing is
//! exported until a person presses one of these buttons.

use rune::Tx;

use super::super::Ui;
use crate::desktop::i18n::tr;

/// What a person chose to copy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Copy {
    Folder,
    Markdown,
    Provenance,
}

/// Copies one of a saved skill's files to the clipboard. A scene with no
/// store says why nothing was copied; a real failure is shown beside the
/// skill, never as a silent no-op.
pub(super) fn copy(ui: &mut Ui, tx: &mut Tx, slug: &str, what: Copy) {
    let Some(store) = &ui.skills.store else {
        if ui.skills.fixture.is_some() {
            return;
        }
        ui.skills.error = Some(tr("Apprentice can't open its skills folder").to_owned());
        return;
    };
    let Some(dir) = store.skill_dir(slug) else {
        return;
    };
    let result = match what {
        Copy::Folder => crate::history::recordings::copy_to_clipboard(&dir),
        Copy::Markdown => crate::history::recordings::copy_to_clipboard(&dir.join("SKILL.md")),
        Copy::Provenance => {
            let Some(provenance) = store.provenance(slug) else {
                ui.skills.error = Some(tr("This skill has no recorded provenance").to_owned());
                return;
            };
            match serde_json::to_string_pretty(&provenance) {
                Ok(json) => {
                    tx.copy(json);
                    Ok(())
                }
                Err(error) => Err(anyhow::anyhow!("{error}")),
            }
        }
    };
    if let Err(error) = result {
        tracing::warn!(%error, ?what, "could not copy a skill");
        ui.skills.error = Some(tr("Apprentice couldn't copy that skill").to_owned());
    } else {
        ui.skills.error = None;
    }
}
