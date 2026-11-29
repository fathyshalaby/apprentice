//! The Skills pane's approved skills: one card each, with the bounded plan
//! Apprentice recorded from its lesson. A person reads the plan, confirms it,
//! and only then may Apprentice perform it. Dry run checks the same bounds
//! without acting, and Stop can end a run before its next step.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{El, col, row, text};

use super::super::Ui;
use super::super::controls::{
    ButtonKind, DESCRIPTION, METRICS, Paint, button, button_enabled, card, note, setting_row,
};
use super::{Armed, RunCommand, RunOutcome, RunStage, Running, small};
use crate::apprentice::execution::{self, RealDriver, RunPlan};
use crate::apprentice::skill::Skill;
use crate::desktop::i18n::{tr, tr_fill, tr_named};

/// Delete skill: the first click asks; the second removes the skill.
fn delete(ui: &mut Ui, slug: &str) {
    if !super::allowed(ui) {
        return;
    }
    let pane = &mut ui.skills;
    if pane.armed.as_ref() != Some(&Armed::Skill(slug.to_owned())) {
        pane.armed = Some(Armed::Skill(slug.to_owned()));
        return;
    }
    pane.armed = None;
    // Nothing is removed while the skill itself can't be.
    if let Err(message) = pane.ready_store() {
        pane.error = Some(message);
        return;
    }
    if let Some(store) = &pane.store
        && let Err(error) = store.delete_skill(slug)
    {
        pane.error = Some(tr_fill("Couldn't delete the skill: {}", &error.to_string()));
        return;
    }
    pane.skills.retain(|s| s.slug != slug);
    pane.outcomes.remove(slug);
    if pane.run_confirm.as_deref() == Some(slug) {
        pane.run_confirm = None;
    }
    if pane.expanded.as_deref() == Some(slug) {
        pane.expanded = None;
    }
    pane.changed();
}

fn toggle(ui: &mut Ui, slug: &str) {
    let pane = &mut ui.skills;
    pane.expanded = if pane.expanded.as_deref() == Some(slug) {
        None
    } else {
        Some(slug.to_owned())
    };
    pane.armed = None;
    pane.run_confirm = None;
}

/// Run is two clicks: the first shows exactly what would happen, the second
/// starts it. A scene records the click and shows a run with no real driver.
fn confirm(ui: &mut Ui, slug: &str, dry: bool) {
    if !super::allowed(ui) || ui.skills.running.is_some() {
        return;
    }
    let Some(skill) = ui.skills.skills.iter().find(|s| s.slug == slug).cloned() else {
        return;
    };
    let Some(plan) = skill.run_plan.clone() else {
        return;
    };
    let pane = &mut ui.skills;
    pane.error = None;
    pane.armed = None;
    pane.run_confirm = None;
    pane.outcomes.remove(slug);
    let of = plan.steps.len();
    if dry {
        if let Err(refusal) = execution::validate(&plan) {
            pane.outcomes
                .insert(slug.to_owned(), RunOutcome::Failed(refusal.message()));
            pane.changed();
            return;
        }
        if let Some(recorded) = &mut pane.fixture {
            recorded.runs.push(RunCommand::Dry(slug.to_owned()));
        }
        pane.outcomes
            .insert(slug.to_owned(), RunOutcome::Dry { of });
        pane.changed();
        return;
    }
    if let Err(refusal) = execution::validate(&plan) {
        pane.outcomes
            .insert(slug.to_owned(), RunOutcome::Failed(refusal.message()));
        pane.changed();
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let rx = match &mut pane.fixture {
        Some(recorded) => {
            recorded.runs.push(RunCommand::Run(slug.to_owned()));
            None
        }
        None => Some(execution::execute(
            slug,
            plan,
            Arc::new(RealDriver),
            cancel.clone(),
        )),
    };
    pane.running = Some(Running {
        slug: slug.to_owned(),
        stage: RunStage::Starting,
        rx,
        cancel,
    });
    pane.changed();
}

fn ask(ui: &mut Ui, slug: &str) {
    if !super::allowed(ui) || ui.skills.running.is_some() {
        return;
    }
    let has_plan = ui
        .skills
        .skills
        .iter()
        .find(|s| s.slug == slug)
        .is_some_and(|s| s.run_plan.is_some());
    if !has_plan {
        return;
    }
    ui.skills.armed = None;
    ui.skills.run_confirm = Some(slug.to_owned());
}

/// Stop refuses another step. The run's own last word lands through
/// `poll_running`, so the card shows a typed outcome rather than a guess.
fn stop(ui: &mut Ui, slug: &str) {
    let Some(running) = &mut ui.skills.running else {
        return;
    };
    if running.slug != slug {
        return;
    }
    running.cancel.store(true, Ordering::Release);
    running.stage = RunStage::Stopping;
    if let Some(recorded) = &mut ui.skills.fixture {
        recorded.runs.push(RunCommand::Stop(slug.to_owned()));
        ui.skills.running = None;
        ui.skills
            .outcomes
            .insert(slug.to_owned(), RunOutcome::Cancelled);
    }
    ui.skills.changed();
}

/// The Skills section, while any skill is saved.
pub(super) fn section(ui: &Ui, p: Paint) -> Option<El> {
    let pane = &ui.skills;
    if pane.skills.is_empty() {
        return None;
    }
    let cards: Vec<El> = pane
        .skills
        .iter()
        .map(|skill| skill_card(ui, p, skill))
        .collect();
    let mut section = col()
        .key("skills")
        .gap(METRICS.label_gap)
        .child(p.section_label(tr("Skills")).mx(METRICS.row_px));
    if let Some(error) = &pane.error {
        section = section.child(
            text(error.as_str())
                .key("skills-error")
                .font(DESCRIPTION)
                .color(p.danger())
                .wrap()
                .mx(METRICS.row_px),
        );
    }
    Some(section.child(col().key("cards").gap(12.0).children(cards)))
}

fn skill_card(ui: &Ui, p: Paint, skill: &Skill) -> El {
    let pane = &ui.skills;
    let slug = skill.slug.clone();
    let open = pane.expanded.as_deref() == Some(skill.slug.as_str());
    let toggle_slug = slug.clone();
    let mut rows = vec![setting_row(
        p,
        "skill",
        &skill.name,
        Some(&summary(ui, skill)),
        small(
            p,
            "toggle-skill",
            if open { tr("Close") } else { tr("Manage") },
            true,
            move |ui: &mut Ui, _| toggle(ui, &toggle_slug),
        ),
    )];
    if !open {
        return card(p, &format!("skill-{slug}"), rows);
    }
    if let Some(plan) = &skill.run_plan {
        rows.push(note(
            "plan-note",
            tr("Only these steps will run."),
            p.muted(),
        ));
        for (index, step) in plan.steps.iter().take(execution::MAX_STEPS).enumerate() {
            rows.push(
                text(step.label())
                    .key(format!("plan-step-{index}"))
                    .font(DESCRIPTION)
                    .color(p.text())
                    .wrap()
                    .mx(METRICS.row_px),
            );
        }
        rows.push(run_controls(ui, p, skill));
        rows.extend(outcome_rows(ui, p, &slug, plan));
    } else {
        rows.push(note(
            "no-plan-note",
            tr("This skill has no steps Apprentice can run."),
            p.muted(),
        ));
    }
    rows.push(skill_actions(ui, p, &slug));
    card(p, &format!("skill-{slug}"), rows)
}

/// What a dry run checked, and what refused the plan, beneath its card.
/// The check reads the saved plan only: it says plainly that no running app
/// was inspected. A run refused by validation shows the same check.
fn outcome_rows(ui: &Ui, p: Paint, slug: &str, plan: &RunPlan) -> Vec<El> {
    let Some(outcome) = ui.skills.outcomes.get(slug) else {
        return Vec::new();
    };
    let check = execution::preflight(plan);
    let dry = matches!(outcome, RunOutcome::Dry { .. });
    let refused = matches!(outcome, RunOutcome::Failed(_)) && check.refusal.is_some();
    if !dry && !refused {
        return Vec::new();
    }
    let mut rows = vec![
        text(&check.geometry)
            .key("dry-geometry")
            .font(DESCRIPTION)
            .color(p.text())
            .wrap()
            .mx(METRICS.row_px),
        text(&check.app_readiness)
            .key("dry-app-readiness")
            .font(DESCRIPTION)
            .color(p.muted())
            .wrap()
            .mx(METRICS.row_px),
    ];
    if let Some(refusal) = &check.refusal {
        rows.push(
            text(tr_fill("Refused: {}", refusal))
                .key("dry-refusal")
                .font(DESCRIPTION)
                .color(p.danger())
                .wrap()
                .mx(METRICS.row_px),
        );
    }
    rows.push(
        text(tr("Planned steps:"))
            .key("dry-steps-label")
            .font(DESCRIPTION)
            .color(p.muted())
            .mx(METRICS.row_px),
    );
    for (index, step) in check.steps.iter().enumerate() {
        rows.push(
            text(step.clone())
                .key(format!("dry-step-{index}"))
                .font(DESCRIPTION)
                .color(p.text())
                .wrap()
                .mx(METRICS.row_px),
        );
    }
    rows
}

fn summary(ui: &Ui, skill: &Skill) -> String {
    let pane = &ui.skills;
    if pane.running.as_ref().is_some_and(|r| r.slug == skill.slug) {
        return stage(pane.running.as_ref().unwrap());
    }
    if let Some(outcome) = pane.outcomes.get(&skill.slug) {
        return outcome_text(outcome);
    }
    let Some(plan) = &skill.run_plan else {
        return tr("No runnable steps recorded").to_owned();
    };
    if plan.steps.is_empty() {
        return tr("No runnable steps recorded").to_owned();
    }
    if plan.steps.len() > execution::MAX_STEPS {
        return tr("Too many steps to run safely").to_owned();
    }
    tr_fill("{} steps ready", &plan.steps.len().to_string())
}

fn stage(running: &Running) -> String {
    match &running.stage {
        RunStage::Starting => tr("Starting…").to_owned(),
        RunStage::Step { n, of } => tr_named(
            "Step {n} of {of}",
            &[("n", &n.to_string()), ("of", &of.to_string())],
        ),
        RunStage::Stopping => tr("Stopping…").to_owned(),
    }
}

fn outcome_text(outcome: &RunOutcome) -> String {
    match outcome {
        RunOutcome::Dry { of } => tr_fill("Dry run checked {} steps", &of.to_string()),
        RunOutcome::Done => tr("Finished").to_owned(),
        RunOutcome::Failed(message) => tr_fill("Couldn't run: {}", message),
        RunOutcome::Cancelled => tr("Stopped").to_owned(),
    }
}

fn run_controls(ui: &Ui, p: Paint, skill: &Skill) -> El {
    let pane = &ui.skills;
    let slug = skill.slug.clone();
    let of = skill.run_plan.as_ref().map_or(0, |plan| plan.steps.len());
    let running = pane.running.as_ref();
    let mine = running.is_some_and(|r| r.slug == slug);
    let busy = running.is_some();
    let confirming = pane.run_confirm.as_deref() == Some(slug.as_str());
    let controls = row()
        .key("run-controls")
        .px(METRICS.row_px)
        .py(14.0)
        .gap(8.0)
        .center_y();
    if mine {
        return controls.child(button(
            p,
            "stop-run-skill",
            tr("Stop"),
            ButtonKind::Secondary,
            move |ui: &mut Ui, _| stop(ui, &slug),
        ));
    }
    if confirming {
        let run_slug = slug.clone();
        let dry_slug = slug.clone();
        return col()
            .key("run-confirmation")
            .px(METRICS.row_px)
            .pb(14.0)
            .gap(METRICS.label_gap)
            .child(
                text(tr_fill("Run these {} steps?", &of.to_string()))
                    .key("run-question")
                    .font(DESCRIPTION)
                    .color(p.text()),
            )
            .child(
                controls
                    .child(button(
                        p,
                        "confirm-run-skill",
                        tr("Run skill"),
                        ButtonKind::Primary,
                        move |ui: &mut Ui, _| confirm(ui, &run_slug, false),
                    ))
                    .child(button(
                        p,
                        "dry-run-skill",
                        tr("Dry run"),
                        ButtonKind::Secondary,
                        move |ui: &mut Ui, _| confirm(ui, &dry_slug, true),
                    ))
                    .child(button(
                        p,
                        "cancel-run-skill",
                        tr("Not now"),
                        ButtonKind::Secondary,
                        move |ui: &mut Ui, _| {
                            ui.skills.run_confirm = None;
                        },
                    )),
            );
    }
    let ask_slug = slug.clone();
    button_enabled(
        p,
        "run-skill",
        tr("Run skill…"),
        ButtonKind::Secondary,
        !busy,
        move |ui: &mut Ui, _| ask(ui, &ask_slug),
    )
    .px(METRICS.row_px)
}

/// Edit and Delete skill, or Delete skill's confirmation.
fn skill_actions(ui: &Ui, p: Paint, slug: &str) -> El {
    let armed = ui.skills.armed.as_ref() == Some(&Armed::Skill(slug.to_owned()));
    let edit_slug = slug.to_owned();
    let delete_slug = slug.to_owned();
    let buttons = row()
        .key("skill-actions")
        .px(METRICS.row_px)
        .py(14.0)
        .gap(8.0)
        .center_y();
    if armed {
        return buttons
            .child(button(
                p,
                "confirm-delete-skill",
                tr("Delete skill"),
                ButtonKind::Danger,
                move |ui: &mut Ui, _| delete(ui, &delete_slug),
            ))
            .child(button(
                p,
                "cancel-delete-skill",
                tr("Cancel"),
                ButtonKind::Secondary,
                |ui: &mut Ui, _| ui.skills.armed = None,
            ));
    }
    buttons
        .child(button(
            p,
            "edit-skill",
            tr("Edit"),
            ButtonKind::Secondary,
            move |ui: &mut Ui, _| super::draft_view::open_skill(ui, &edit_slug),
        ))
        .child(button(
            p,
            "delete-skill",
            tr("Delete skill…"),
            ButtonKind::Secondary,
            move |ui: &mut Ui, _| delete(ui, &delete_slug),
        ))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;

    use rune::text::TextSystem;
    use rune::{Env, Runtime};

    use super::super::super::{SCENES, Service, Ui, offscreen, on_key, poll, view};
    use super::super::{RunCommand, RunOutcome, RunStage, Running};
    use crate::app_settings::AppSettings;
    use crate::apprentice::execution::{PlanStep, Progress as RunProgress};

    const SIZE: (f32, f32) = (980.0, 2400.0);

    fn runtime() -> Runtime<Ui> {
        let mut state = Ui::with(AppSettings::default(), Service::Fixture(Vec::new()));
        let (_, apply) = SCENES
            .iter()
            .find(|(name, _)| *name == "mac-skills-list")
            .unwrap();
        apply(&mut state);
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let text = TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
        let mut rt = offscreen::runtime(state, view, SIZE, env, text);
        rt.poll = Some(poll);
        rt.on_key = Some(on_key);
        rt.settle_all();
        rt.frame(0.0);
        rt
    }

    fn settle(rt: &mut Runtime<Ui>) {
        for _ in 0..30 {
            rt.frame(1.0 / 30.0);
        }
        rt.settle_all();
        rt.frame(0.0);
    }

    fn refresh(rt: &mut Runtime<Ui>) {
        rt.invalidate();
        settle(rt);
    }

    fn tap(rt: &mut Runtime<Ui>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(rt);
    }

    fn texts(rt: &Runtime<Ui>) -> Vec<String> {
        rt.elements().into_iter().filter_map(|e| e.text).collect()
    }

    fn shows(rt: &Runtime<Ui>, expected: &str) -> bool {
        texts(rt).iter().any(|text| text == expected)
    }

    fn recorded(rt: &Runtime<Ui>) -> &super::super::Recorded {
        rt.state
            .skills
            .fixture
            .as_ref()
            .expect("scenes record what the pane would do")
    }

    fn planned_slug(rt: &Runtime<Ui>) -> String {
        rt.state.skills.skills[0].slug.clone()
    }

    #[test]
    fn a_dry_run_shows_what_was_checked() {
        let mut rt = runtime();
        let slug = planned_slug(&rt);
        tap(&mut rt, "run-skill");
        tap(&mut rt, "dry-run-skill");
        assert_eq!(recorded(&rt).runs, [RunCommand::Dry(slug.clone())]);
        let shown = texts(&rt);
        for expected in [
            "Dry run checked 3 steps",
            "Checked display: 1512 × 982",
            "App readiness: not checked by preflight",
            "Planned steps:",
            "1. Open Mail",
            "2. Click",
            "3. Press ⌘S",
        ] {
            assert!(
                shown.iter().any(|text| text == expected),
                "no {expected:?} in {shown:?}"
            );
        }
        assert!(rt.state.skills.running.is_none());
    }

    #[test]
    fn a_refused_dry_run_names_the_step() {
        let mut rt = runtime();
        rt.state.skills.skills[0].run_plan.as_mut().unwrap().steps[1] =
            PlanStep::Click { x: 1.5, y: 0.5 };
        refresh(&mut rt);
        tap(&mut rt, "run-skill");
        tap(&mut rt, "dry-run-skill");
        assert!(
            shows(
                &rt,
                "Refused: Step 2 has a coordinate outside the recorded display"
            ),
            "{:?}",
            texts(&rt)
        );
        assert!(shows(&rt, "2. Click"), "{:?}", texts(&rt));
    }

    #[test]
    fn the_run_thread_waits_before_numbering_its_first_step() {
        let mut rt = runtime();
        let slug = planned_slug(&rt);
        tap(&mut rt, "run-skill");
        tap(&mut rt, "confirm-run-skill");
        let (send, rx) = mpsc::channel();
        rt.state.skills.running = Some(Running {
            slug: slug.clone(),
            stage: RunStage::Starting,
            rx: Some(rx),
            cancel: Arc::new(AtomicBool::new(false)),
        });
        send.send(RunProgress::READY).unwrap();
        refresh(&mut rt);
        assert!(shows(&rt, "Starting…"), "{:?}", texts(&rt));
        assert!(!shows(&rt, "Step 0 of 0"), "{:?}", texts(&rt));

        send.send(RunProgress::Step { n: 1, of: 3 }).unwrap();
        refresh(&mut rt);
        assert!(shows(&rt, "Step 1 of 3"), "{:?}", texts(&rt));
    }

    #[test]
    fn a_failed_step_is_numbered_before_its_reason() {
        let mut rt = runtime();
        let slug = planned_slug(&rt);
        tap(&mut rt, "run-skill");
        tap(&mut rt, "confirm-run-skill");
        assert_eq!(recorded(&rt).runs, [RunCommand::Run(slug.clone())]);
        let (send, rx) = mpsc::channel();
        rt.state.skills.running = Some(Running {
            slug: slug.clone(),
            stage: RunStage::Starting,
            rx: Some(rx),
            cancel: Arc::new(AtomicBool::new(false)),
        });
        send.send(RunProgress::Failed("Step 2 failed: can't press it".into()))
            .unwrap();
        refresh(&mut rt);
        assert_eq!(
            rt.state.skills.outcomes.get(&slug),
            Some(&RunOutcome::Failed("Step 2 failed: can't press it".into()))
        );
        assert!(
            shows(&rt, "Couldn't run: Step 2 failed: can't press it"),
            "{:?}",
            texts(&rt)
        );
    }
}
