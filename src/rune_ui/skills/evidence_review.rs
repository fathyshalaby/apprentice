//! The pre-draft evidence review. Every exact narration, window, click,
//! drag, drawing, scroll and key press line is listed with a switch; every
//! keyframe is listed by ID and time. A line or frame switched off never
//! reaches the model or the saved draft.

use rune::{El, col, row, text};

use super::super::Ui;
use super::super::controls::{ButtonKind, DESCRIPTION, METRICS, Paint, button, section_with};
use super::{close_review, draft, toggle_frame, toggle_line};
use crate::desktop::i18n::{tr, tr_named};

/// How tall the exact evidence lists grow before they scroll.
const LIST_HEIGHT: f32 = 320.0;

pub(super) fn section(ui: &Ui, p: Paint) -> Option<El> {
    let review = ui.skills.review.as_ref()?;
    let lesson = review.lesson.clone();
    let included_lines = review
        .overview
        .lines
        .iter()
        .filter(|line| !review.exclusions.excludes_line(&line.id))
        .count();
    let excluded_lines = review.overview.lines.len() - included_lines;
    let included_frames = review
        .overview
        .frames
        .iter()
        .filter(|frame| !review.exclusions.excludes_frame(&frame.id))
        .count();
    let excluded_frames = review.overview.frames.len() - included_frames;
    let summary = tr_named(
        "The model will read {lines} lines and {frames} screenshots; {excluded_lines} lines and {excluded_frames} screenshots left out",
        &[
            ("lines", &included_lines.to_string()),
            ("frames", &included_frames.to_string()),
            ("excluded_lines", &excluded_lines.to_string()),
            ("excluded_frames", &excluded_frames.to_string()),
        ],
    );

    let mut lines = Vec::new();
    for line in &review.overview.lines {
        let id = line.id.clone();
        let key = format!("evidence-line-{}", line.id);
        lines.push(super::super::controls::toggle_row(
            p,
            &key,
            &line.text,
            None,
            !review.exclusions.excludes_line(&line.id),
            move |ui: &mut Ui| toggle_line(ui, &id),
        ));
    }
    let mut frames = Vec::new();
    for frame in &review.overview.frames {
        let id = frame.id.clone();
        let key = format!("evidence-frame-{}", frame.id);
        let label = format!("{} · {:.1}s", frame.id, frame.t_ms as f64 / 1_000.0);
        frames.push(super::super::controls::toggle_row(
            p,
            &key,
            &label,
            None,
            !review.exclusions.excludes_frame(&frame.id),
            move |ui: &mut Ui| toggle_frame(ui, &id),
        ));
    }

    let lists = col()
        .key("evidence-lists")
        .max_h(LIST_HEIGHT)
        .shrink()
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .key("evidence-lists-inset")
                .gap(4.0)
                .child(
                    text(tr("Exact lesson notes"))
                        .key("lines-label")
                        .font(p.k.ty.ui_medium)
                        .color(p.text()),
                )
                .children(lines)
                .child(
                    text(tr("Screenshots"))
                        .key("frames-label")
                        .font(p.k.ty.ui_medium)
                        .color(p.text()),
                )
                .children(frames),
        );

    let body = col()
        .key("evidence-body")
        .px(METRICS.row_px)
        .py(12.0)
        .gap(10.0)
        .child(
            text(tr(
                "Leave out anything private before you draft. What you leave out is never sent to the model or saved with the skill.",
            ))
            .key("review-note")
            .font(DESCRIPTION)
            .color(p.muted())
            .wrap(),
        )
        .child(
            text(summary)
                .key("review-summary")
                .font(DESCRIPTION)
                .color(p.text())
                .wrap(),
        )
        .child(lists)
        .child(
            row()
                .key("review-actions")
                .gap(8.0)
                .child(button(
                    p,
                    "draft-with-selection",
                    tr("Draft skill with selection"),
                    ButtonKind::Secondary,
                    move |ui: &mut Ui, _| draft(ui, &lesson),
                )),
        );

    Some(section_with(
        p,
        "evidence-review",
        tr("Evidence review"),
        super::small(
            p,
            "close-evidence-review",
            tr("Close"),
            true,
            |ui: &mut Ui, _| close_review(ui),
        ),
        vec![body],
    ))
}
