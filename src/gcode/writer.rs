use std::fmt::Write as _;

use crate::gcode::arcs::{self, FittedArc};
use crate::gcode::dialect::{GCodeOptions, LaserMode};
use crate::gcode::toolpath::{Move, MoveKind, Toolpath};

/// Render toolpaths as a GRBL 1.1 job.
///
/// The file is self-contained: metric units, absolute positioning, XY plane and
/// a laser mode command. It never contains controller configuration.
pub struct GCodeWriter {
    options: GCodeOptions,
}

/// State carried across toolpath chunks.
pub struct WriterChunk {
    air_on: bool,
    laser_command: &'static str,
    index: usize,
}

impl GCodeWriter {
    pub fn new(options: GCodeOptions) -> Self {
        Self { options }
    }

    /// Write the fixed header and return the state shared by every chunk.
    pub fn begin(&self, out: &mut String) -> WriterChunk {
        let newline = self.newline();
        if self.options.include_comments {
            let _ = write!(out, "(BeamBurin job){newline}");
        }
        let _ = write!(out, "G21{newline}");
        let _ = write!(out, "G90{newline}");
        let _ = write!(out, "G17{newline}");
        let initial_command = self
            .options
            .dialect
            .laser_command(self.options.laser_mode == LaserMode::ConstantPower);
        let _ = write!(out, "{initial_command}{newline}");
        WriterChunk {
            air_on: false,
            laser_command: initial_command,
            index: 0,
        }
    }

    /// Write the fixed footer.
    pub fn finish(&self, out: &mut String) {
        let newline = self.newline();
        let _ = write!(out, "S0{newline}");
        let _ = write!(out, "M5{newline}");
    }

    /// Append one toolpath to `out`, carrying air and laser state in `state`.
    #[allow(clippy::too_many_lines)]
    pub fn toolpath(&self, out: &mut String, toolpath: &Toolpath, state: &mut WriterChunk) {
        let newline = self.newline();
        let precision = self.options.decimals as usize;
        if toolpath.air_assist && !state.air_on {
            let _ = write!(out, "M8{newline}");
            state.air_on = true;
        } else if !toolpath.air_assist && state.air_on {
            let _ = write!(out, "M9{newline}");
            state.air_on = false;
        }
        if self.options.dialect.supports_dynamic_power() {
            let command = self.options.dialect.laser_command(toolpath.constant_power);
            if command != state.laser_command {
                let _ = write!(out, "{command}{newline}");
                state.laser_command = command;
            }
        }
        if self.options.include_comments {
            let operation = toolpath
                .operation_name
                .as_deref()
                .unwrap_or("Default parameters");
            let power = match toolpath.min_power {
                Some(min) => format!("S{min:.0}-S{:.0}", toolpath.power),
                None => format!("S{:.0}", toolpath.power),
            };
            let _ = write!(
                out,
                "(Operation {}: {} - {} | F{:.0} {power} x{}){newline}",
                state.index + 1,
                operation.replace(['(', ')'], " "),
                toolpath.name.replace(['(', ')'], " "),
                toolpath.speed,
                toolpath.passes
            );
        }
        let _ = write!(out, "S0{newline}");
        let mut position: Option<(f64, f64)> = None;
        let mut laser_on = false;
        let mut current_power = 0.0;
        let moves = apply_ramp(&toolpath.moves, toolpath.power, toolpath.ramp_length_mm);
        let overcut = apply_ramp(&toolpath.overcut, toolpath.power, toolpath.ramp_length_mm);
        for pass in 0..toolpath.passes {
            if pass > 0 {
                let _ = write!(out, "S0{newline}");
            }
            laser_on = false;
            current_power = 0.0;
            let mut index = 0;
            while index < moves.len() {
                let movement = moves[index];
                match movement.kind {
                    MoveKind::Travel => {
                        if laser_on {
                            let _ = write!(out, "S0{newline}");
                            laser_on = false;
                            current_power = 0.0;
                        }
                        if self.options.include_travel || pass == 0 {
                            let _ = write!(
                                out,
                                "G0 X{} Y{}{newline}",
                                fmt_num(movement.x, precision),
                                fmt_num(movement.y, precision)
                            );
                        }
                        position = Some((movement.x, movement.y));
                        index += 1;
                    }
                    MoveKind::Cut => {
                        let power = movement.power.unwrap_or(toolpath.power);
                        let arc = if self.options.arcs {
                            position.and_then(|start| {
                                arc_run(&moves, index, start, power, toolpath.power)
                            })
                        } else {
                            None
                        };
                        if let Some(arc) = arc {
                            let command = if arc.clockwise { "G2" } else { "G3" };
                            if laser_on {
                                if (power - current_power).abs() > 0.5 {
                                    let _ = write!(out, "S{power:.0}{newline}");
                                    current_power = power;
                                }
                                let _ = write!(
                                    out,
                                    "{command} X{} Y{} I{} J{}{newline}",
                                    fmt_num(arc.x, precision),
                                    fmt_num(arc.y, precision),
                                    fmt_num(arc.i, precision),
                                    fmt_num(arc.j, precision)
                                );
                            } else {
                                let _ = write!(
                                    out,
                                    "{command} X{} Y{} I{} J{} F{:.0} S{power:.0}{newline}",
                                    fmt_num(arc.x, precision),
                                    fmt_num(arc.y, precision),
                                    fmt_num(arc.i, precision),
                                    fmt_num(arc.j, precision),
                                    toolpath.speed
                                );
                                laser_on = true;
                                current_power = power;
                            }
                            position = Some((arc.x, arc.y));
                            index += arc.moves;
                        } else {
                            if laser_on {
                                if (power - current_power).abs() > 0.5 {
                                    let _ = write!(out, "S{power:.0}{newline}");
                                    current_power = power;
                                }
                                let _ = write!(
                                    out,
                                    "G1 X{} Y{}{newline}",
                                    fmt_num(movement.x, precision),
                                    fmt_num(movement.y, precision)
                                );
                            } else {
                                let _ = write!(
                                    out,
                                    "G1 X{} Y{} F{:.0} S{power:.0}{newline}",
                                    fmt_num(movement.x, precision),
                                    fmt_num(movement.y, precision),
                                    toolpath.speed
                                );
                                laser_on = true;
                                current_power = power;
                            }
                            position = Some((movement.x, movement.y));
                            index += 1;
                        }
                    }
                }
            }
        }
        // The overcut tail is emitted once, after every pass has run.
        for movement in &overcut {
            match movement.kind {
                MoveKind::Travel => {
                    if position.is_some_and(|(x, y)| {
                        (x - movement.x).abs() <= 1e-9 && (y - movement.y).abs() <= 1e-9
                    }) {
                        continue;
                    }
                    if laser_on {
                        let _ = write!(out, "S0{newline}");
                        laser_on = false;
                        current_power = 0.0;
                    }
                    let _ = write!(
                        out,
                        "G0 X{} Y{}{newline}",
                        fmt_num(movement.x, precision),
                        fmt_num(movement.y, precision)
                    );
                    position = Some((movement.x, movement.y));
                }
                MoveKind::Cut => {
                    let power = movement.power.unwrap_or(toolpath.power);
                    let same_pos =
                        position.is_some_and(|(x, y)| same_position(x, y, movement.x, movement.y));
                    if same_pos {
                        if laser_on && (power - current_power).abs() > 0.5 {
                            let _ = write!(out, "S{power:.0}{newline}");
                        }
                        current_power = power;
                        continue;
                    }
                    if laser_on {
                        if (power - current_power).abs() > 0.5 {
                            let _ = write!(out, "S{power:.0}{newline}");
                            current_power = power;
                        }
                        let _ = write!(
                            out,
                            "G1 X{} Y{}{newline}",
                            fmt_num(movement.x, precision),
                            fmt_num(movement.y, precision)
                        );
                    } else {
                        let _ = write!(
                            out,
                            "G1 X{} Y{} F{:.0} S{power:.0}{newline}",
                            fmt_num(movement.x, precision),
                            fmt_num(movement.y, precision),
                            toolpath.speed
                        );
                        laser_on = true;
                        current_power = power;
                    }
                    position = Some((movement.x, movement.y));
                }
            }
        }
        state.index += 1;
    }

    pub fn render(&self, toolpaths: &[Toolpath]) -> String {
        let mut out = String::new();
        let mut state = self.begin(&mut out);
        for toolpath in toolpaths {
            self.toolpath(&mut out, toolpath, &mut state);
        }
        self.finish(&mut out);
        out
    }

    fn newline(&self) -> &'static str {
        if self.options.line_ending_crlf {
            "\r\n"
        } else {
            "\n"
        }
    }
}

/// Longest run of cut moves that fits one circle, starting at `start_index`.
///
/// The run stops at the first travel, power change or point that leaves the
/// circle, so an arc never carries a power change inside it.
fn apply_ramp(moves: &[Move], default_power: f64, ramp_length_mm: f64) -> Vec<Move> {
    if ramp_length_mm <= 0.0 || moves.is_empty() {
        return moves.to_vec();
    }
    let mut out = Vec::with_capacity(moves.len());
    let mut pos: Option<(f64, f64)> = None;
    let mut i = 0;
    while i < moves.len() {
        if moves[i].kind != MoveKind::Cut {
            pos = Some((moves[i].x, moves[i].y));
            out.push(moves[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < moves.len() && moves[i].kind == MoveKind::Cut {
            i += 1;
        }
        let run = &moves[start..i];
        let ramped = ramp_run(pos, run, default_power, ramp_length_mm);
        if let Some(last) = ramped.last() {
            pos = Some((last.x, last.y));
        }
        out.extend(ramped);
    }
    out
}

fn ramp_run(
    start_pos: Option<(f64, f64)>,
    run: &[Move],
    default_power: f64,
    ramp_length_mm: f64,
) -> Vec<Move> {
    if run.is_empty() {
        return Vec::new();
    }
    let mut points: Vec<(f64, f64, f64)> = Vec::with_capacity(run.len() + 1);
    if let Some((sx, sy)) = start_pos {
        points.push((sx, sy, run[0].power.unwrap_or(default_power)));
    }
    for m in run {
        points.push((m.x, m.y, m.power.unwrap_or(default_power)));
    }
    if points.len() < 2 {
        return run.to_vec();
    }
    let mut lengths = Vec::with_capacity(points.len() - 1);
    let mut total = 0.0;
    for pair in points.windows(2) {
        let len = ((pair[1].0 - pair[0].0).powi(2) + (pair[1].1 - pair[0].1).powi(2)).sqrt();
        lengths.push(len);
        total += len;
    }
    if total <= 1e-9 {
        return run.to_vec();
    }
    let ramp = ramp_length_mm.min(total / 2.0);
    if ramp <= 1e-9 {
        return run.to_vec();
    }
    let mut boundaries = vec![0.0, ramp, (total - ramp).max(ramp), total];
    boundaries.sort_by(f64::total_cmp);
    boundaries.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);

    let mut out = Vec::new();
    let has_start = start_pos.is_some();
    if !has_start {
        let base = points[0].2;
        out.push(Move {
            kind: MoveKind::Cut,
            x: points[0].0,
            y: points[0].1,
            power: Some(base * ramp_factor(0.0, total, ramp)),
        });
    }

    let mut travelled = 0.0;
    for (seg_idx, pair) in points.windows(2).enumerate() {
        let seg_len = lengths[seg_idx];
        let seg_start = travelled;
        let seg_end = travelled + seg_len;
        let (x0, y0, power0) = pair[0];
        let (x1, y1, power1) = pair[1];
        let mut local: Vec<f64> = boundaries
            .iter()
            .copied()
            .filter(|b| *b > seg_start + 1e-9 && *b < seg_end - 1e-9)
            .collect();
        local.sort_by(f64::total_cmp);
        local.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);

        let mut prev_d = seg_start;
        let mut prev_power = power0;
        for d in local {
            let t = (d - seg_start) / seg_len;
            let x = x0 + (x1 - x0) * t;
            let y = y0 + (y1 - y0) * t;
            let base = prev_power + (power1 - prev_power) * ((d - prev_d) / seg_len.max(1e-9));
            out.push(Move {
                kind: MoveKind::Cut,
                x,
                y,
                power: Some(base * ramp_factor(d, total, ramp)),
            });
            prev_d = d;
            prev_power = base;
        }
        let end_factor = ramp_factor(seg_end, total, ramp);
        let base_end =
            prev_power + (power1 - prev_power) * ((seg_end - prev_d) / seg_len.max(1e-9));
        out.push(Move {
            kind: MoveKind::Cut,
            x: x1,
            y: y1,
            power: Some(base_end * end_factor),
        });
        travelled = seg_end;
    }

    out
}

fn ramp_factor(distance: f64, total: f64, ramp: f64) -> f64 {
    if ramp <= 1e-9 {
        return 1.0;
    }
    if distance < ramp {
        (distance / ramp).clamp(0.0, 1.0)
    } else if distance > total - ramp {
        ((total - distance) / ramp).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn arc_run(
    moves: &[Move],
    start_index: usize,
    start: (f64, f64),
    power: f64,
    default_power: f64,
) -> Option<FittedArc> {
    let mut points = vec![start];
    let mut best = None;
    for movement in &moves[start_index..] {
        if movement.kind != MoveKind::Cut {
            break;
        }
        if (movement.power.unwrap_or(default_power) - power).abs() > 1e-9 {
            break;
        }
        points.push((movement.x, movement.y));
        if points.len() < arcs::MIN_POINTS {
            continue;
        }
        match arcs::fit(&points) {
            Some(arc) => best = Some(arc),
            None => break,
        }
    }
    best
}

fn fmt_num(value: f64, decimals: usize) -> String {
    let mut text = format!("{value:.decimals$}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "-0" {
        text = "0".to_string();
    }
    text
}

fn same_position(x1: f64, y1: f64, x2: f64, y2: f64) -> bool {
    (x1 - x2).abs() <= 1e-9 && (y1 - y2).abs() <= 1e-9
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcode::dialect::LaserMode;

    #[test]
    fn air_assist_and_constant_power_follow_the_toolpaths() {
        let mut assisted = Toolpath::new("Cut", 1000.0, 500.0, 1)
            .with_air_assist(true)
            .with_constant_power(true);
        assisted.push(MoveKind::Travel, 0.0, 0.0);
        assisted.push(MoveKind::Cut, 10.0, 0.0);
        let mut plain = Toolpath::new("Engrave", 800.0, 300.0, 1);
        plain.push(MoveKind::Travel, 0.0, 5.0);
        plain.push(MoveKind::Cut, 10.0, 5.0);
        let text = GCodeWriter::new(GCodeOptions::default()).render(&[assisted, plain]);
        assert!(text.contains("M8"), "air assist was not enabled\n{text}");
        assert!(
            text.contains("M3"),
            "constant power was not selected\n{text}"
        );
        assert!(text.contains("M9"), "air assist was not disabled\n{text}");
        assert!(
            text.matches("M4").count() >= 2,
            "dynamic power was not restored\n{text}"
        );
    }

    fn sample() -> Toolpath {
        let mut toolpath = Toolpath::new("Outline", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 5.0);
        toolpath
    }

    #[test]
    fn header_and_footer() {
        let writer = GCodeWriter::new(GCodeOptions::default());
        let text = writer.render(&[]);
        for expected in ["G21", "G90", "G17", "M4", "M5"] {
            assert!(text.contains(expected), "missing {expected}");
        }
    }

    #[test]
    fn cut_sets_feed_and_power() {
        let writer = GCodeWriter::new(GCodeOptions::default());
        let text = writer.render(&[sample()]);
        assert!(text.contains("G1 X10 Y0 F1000 S500"));
        assert_eq!(text.matches("G1 X").count(), 2);
    }

    #[test]
    fn the_comment_shows_the_power_range_when_there_is_a_minimum() {
        let writer = GCodeWriter::new(GCodeOptions::default());
        let text = writer.render(&[sample()]);
        assert!(text.contains("S500 x1"), "{text}");

        let ranged = sample().with_min_power(Some(200.0));
        let text = writer.render(&[ranged]);
        assert!(text.contains("S200-S500 x1"), "{text}");
    }

    #[test]
    fn travel_can_be_omitted_after_first_pass() {
        let options = GCodeOptions {
            include_travel: false,
            include_comments: false,
            ..GCodeOptions::default()
        };
        let writer = GCodeWriter::new(options);
        let text = writer.render(&[sample()]);
        assert_eq!(text.matches("G0 ").count(), 1);
    }

    #[test]
    fn a_move_can_change_the_power_without_turning_the_laser_off() {
        let mut toolpath = Toolpath::new("Raster", 3000.0, 800.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push_powered(MoveKind::Cut, 1.0, 0.0, 800.0);
        toolpath.push_powered(MoveKind::Cut, 2.0, 0.0, 400.0);
        toolpath.push_powered(MoveKind::Cut, 3.0, 0.0, 400.0);
        toolpath.push_powered(MoveKind::Cut, 4.0, 0.0, 0.0);
        let text = GCodeWriter::new(GCodeOptions::default()).render(&[toolpath]);
        assert!(text.contains("G1 X1 Y0 F3000 S800"), "{text}");
        assert_eq!(text.matches("S400").count(), 1, "{text}");
        assert_eq!(text.matches("S800").count(), 2, "{text}");
        // The pass start, the change to zero power and the footer.
        assert_eq!(text.matches("S0").count(), 3, "{text}");
        // The unchanged power is not repeated for the third move.
        assert_eq!(text.matches("G1 X").count(), 4, "{text}");
    }

    #[test]
    fn passes_repeat_cuts() {
        let mut toolpath = sample();
        toolpath.passes = 2;
        let writer = GCodeWriter::new(GCodeOptions::default());
        let text = writer.render(&[toolpath]);
        assert_eq!(text.matches("G1 X").count(), 4);
    }

    #[test]
    fn the_overcut_tail_is_emitted_once_after_the_passes() {
        let mut toolpath = sample();
        toolpath.passes = 3;
        toolpath.overcut = vec![
            Move {
                kind: MoveKind::Travel,
                x: 0.0,
                y: 0.0,
                power: None,
            },
            Move {
                kind: MoveKind::Cut,
                x: 2.0,
                y: 0.0,
                power: None,
            },
        ];
        let text = GCodeWriter::new(GCodeOptions::default()).render(&[toolpath]);
        // Two cuts per pass, plus the tail once.
        assert_eq!(text.matches("G1 X").count(), 7, "{text}");
        assert_eq!(text.matches("G1 X2 Y0").count(), 1, "{text}");
        assert!(text.contains("G1 X2 Y0 F1000 S500"), "{text}");
    }

    #[test]
    fn ramp_length_scales_power_up_and_down() {
        let mut toolpath = Toolpath::new("Line", 1000.0, 1000.0, 1);
        toolpath.ramp_length_mm = 2.0;
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 0.0);
        let text = GCodeWriter::new(GCodeOptions {
            include_comments: false,
            ..GCodeOptions::default()
        })
        .render(&[toolpath]);
        // Ramp should insert intermediate points and vary S.
        assert!(text.contains("S0"), "{text}");
        assert!(text.contains("S1000"), "{text}");
        // Should have ramp-up and ramp-down: more than a single cut move.
        assert!(text.matches("G1 X").count() >= 3, "{text}");
        let s_values: Vec<f64> = text
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("S") {
                    if rest
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
                    {
                        return rest.parse().ok();
                    }
                }
                let pos = line.find(" S")?;
                let rest = &line[pos + 2..];
                let num: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                    .collect();
                num.parse().ok()
            })
            .collect();
        // first cut power should be low/0 at start, reach full, end low.
        let cut_s: Vec<f64> = s_values.into_iter().filter(|v| *v >= 0.0).collect();
        assert!(cut_s.iter().any(|v| (*v - 1000.0).abs() < 1.0), "{text}");
        assert!(cut_s.iter().any(|v| *v < 500.0), "{text}");
    }

    #[test]
    fn ramp_length_zero_keeps_constant_power() {
        let mut toolpath = Toolpath::new("Line", 1000.0, 800.0, 1);
        toolpath.ramp_length_mm = 0.0;
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 0.0);
        let text = GCodeWriter::new(GCodeOptions {
            include_comments: false,
            ..GCodeOptions::default()
        })
        .render(&[toolpath]);
        assert_eq!(text.matches("G1 X").count(), 1, "{text}");
        assert!(text.contains("S800"), "{text}");
    }

    #[test]
    fn an_empty_overcut_adds_no_moves() {
        let plain = GCodeWriter::new(GCodeOptions::default()).render(&[sample()]);
        let mut with_empty = sample();
        with_empty.overcut = Vec::new();
        let empty = GCodeWriter::new(GCodeOptions::default()).render(&[with_empty]);
        assert_eq!(plain, empty);
    }

    #[test]
    fn laser_mode_is_respected() {
        let options = GCodeOptions {
            laser_mode: LaserMode::ConstantPower,
            ..GCodeOptions::default()
        };
        let text = GCodeWriter::new(options).render(&[]);
        assert!(text.contains("M3"));
        assert!(!text.contains("M4"));
    }

    #[test]
    fn crlf_when_requested() {
        let options = GCodeOptions {
            line_ending_crlf: true,
            ..GCodeOptions::default()
        };
        let text = GCodeWriter::new(options).render(&[]);
        assert!(text.contains("\r\n"));
        assert!(!text.replace("\r\n", "").contains('\n'));
    }

    fn circle_toolpath() -> Toolpath {
        let mut toolpath = Toolpath::new("Circle", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 10.0, 0.0);
        for step in 1..=120 {
            #[allow(clippy::cast_precision_loss)]
            let angle = std::f64::consts::TAU * f64::from(step) / 120.0;
            toolpath.push(MoveKind::Cut, 10.0 * angle.cos(), 10.0 * angle.sin());
        }
        toolpath
    }

    #[test]
    fn arcs_are_off_by_default() {
        let text = GCodeWriter::new(GCodeOptions::default()).render(&[circle_toolpath()]);
        assert!(!text.contains("G2 "), "{text}");
        assert!(!text.contains("G3 "), "{text}");
        assert_eq!(text.matches("G1 X").count(), 120);
    }

    #[test]
    fn a_circle_becomes_one_arc_when_enabled() {
        let options = GCodeOptions {
            arcs: true,
            ..GCodeOptions::default()
        };
        let text = GCodeWriter::new(options).render(&[circle_toolpath()]);
        assert_eq!(text.matches("G3 ").count(), 1, "{text}");
        // The closing move stays a straight line, which keeps the file valid
        // for senders that reject full-circle I/J arcs.
        assert_eq!(text.matches("G1 X").count(), 1, "{text}");
        assert!(text.contains("I-10"), "{text}");
        assert!(text.contains("J0"), "{text}");
        assert!(text.contains("F1000 S500"), "{text}");
    }

    #[test]
    fn a_polygon_keeps_its_straight_lines_with_arcs_on() {
        let mut toolpath = Toolpath::new("Square", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        for (x, y) in [(10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0)] {
            toolpath.push(MoveKind::Cut, x, y);
        }
        let options = GCodeOptions {
            arcs: true,
            ..GCodeOptions::default()
        };
        let text = GCodeWriter::new(options).render(&[toolpath]);
        assert!(!text.contains("G2 "), "{text}");
        assert!(!text.contains("G3 "), "{text}");
        assert_eq!(text.matches("G1 X").count(), 4);
    }

    #[test]
    fn the_external_viewer_reads_the_arc_output() {
        let options = GCodeOptions {
            arcs: true,
            ..GCodeOptions::default()
        };
        let text = GCodeWriter::new(options).render(&[circle_toolpath()]);
        let program = crate::gcode::external::parse(&text);
        // A radius of 10 mm gives a circumference of about 62.8 mm.
        assert!(
            (program.cut_length_mm - 62.8).abs() < 0.5,
            "{}",
            program.cut_length_mm
        );
        assert!(
            !program
                .warnings
                .iter()
                .any(|warning| warning.contains("arc")),
            "{:?}",
            program.warnings
        );
    }

    #[test]
    fn a_power_change_breaks_the_arc() {
        let mut toolpath = Toolpath::new("Raster", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 10.0, 0.0);
        for step in 1..=60 {
            #[allow(clippy::cast_precision_loss)]
            let angle = std::f64::consts::TAU * f64::from(step) / 120.0;
            toolpath.push(MoveKind::Cut, 10.0 * angle.cos(), 10.0 * angle.sin());
        }
        toolpath.push_powered(MoveKind::Cut, 10.0, 0.0, 250.0);
        let options = GCodeOptions {
            arcs: true,
            ..GCodeOptions::default()
        };
        let text = GCodeWriter::new(options).render(&[toolpath]);
        // The half circle is one arc and the move at a different power is a
        // straight line.
        assert_eq!(text.matches("G3 ").count(), 1, "{text}");
        assert!(text.contains("G1 X10 Y0"), "{text}");
        assert!(text.contains("S250"), "{text}");
    }
}
