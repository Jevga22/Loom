use super::{
    Point,
    caret_places::{LONGEST_LINE, Place, content},
    characters::Characters,
    field::FieldError,
    field_display::{FieldGeometry, FieldSpot},
    field_geometry::{FieldBytes, FieldLayout, ShapedField},
};
use crate::model::Frame;

pub(super) fn contains(frame: Frame, point: Point) -> bool {
    point.x >= frame.x && point.x < frame.x + frame.width && point.y >= frame.y && point.y < frame.y + frame.height
}

pub(super) fn adjacent_line(
    i: usize, count: usize, right: bool, text: &str, continues: impl Fn(usize) -> bool, rtl: impl Fn(usize) -> bool,
) -> Option<usize> {
    let edge = |mut i: usize, end: bool| {
        if end {
            while continues(i) {
                i += 1;
            }
        } else {
            while i > 0 && continues(i - 1) {
                i -= 1;
            }
        }
        i
    };
    let forward = right != rtl(i);
    let next = if forward && continues(i) {
        i + 1
    } else if !forward && i > 0 && continues(i - 1) {
        i - 1
    } else {
        let later = right != crate::builtins::text::starts_right_to_left(text);
        let last = edge(i, later);
        let other = match (later, last) {
            (true, _) => last + 1,
            (false, 0) => return None,
            (false, _) => last - 1,
        };
        if other >= count {
            return None;
        }
        edge(other, right == rtl(other))
    };
    Some(next)
}

fn secure_unit(ends: &[usize], byte: usize) -> usize {
    (byte / 3).min(ends.len()).checked_sub(1).map_or(0, |i| ends[i])
}

impl<S: ShapedField> FieldLayout<'_, S> {
    fn line_at(&self, y: f64) -> usize {
        let Some(last) = self.lines.len().checked_sub(1) else {
            return 0;
        };
        let height = self.lines.get(1).map_or(1.0, |line| (line.baseline - self.lines[0].baseline).max(1.0));
        (((y - self.placement.top) / height) as usize).min(last)
    }

    fn unit_at(&self, rules: &impl Characters, line: usize, byte: usize) -> Result<usize, FieldError> {
        let prefix = match self.bytes {
            FieldBytes::Secure { grapheme_ends } => {
                return Ok(secure_unit(grapheme_ends, byte));
            }
            FieldBytes::Plain { prefix } => prefix,
        };
        let end = content(self.edit.text(), prefix, self.lines, line).map(|content| prefix + content.end);
        let byte = end.map_or(byte, |end| byte.min(end));
        self.edit.grapheme_boundary(rules, self.edit.utf16_for_byte(byte.saturating_sub(prefix)), false)
    }

    pub fn spot_at(&self, rules: &impl Characters, point: Point) -> Result<FieldSpot, FieldError> {
        let line = self.line_at(point.y);
        self.spot_on(rules, line, point.x)
    }

    fn spot_on(&self, rules: &impl Characters, line: usize, x: f64) -> Result<FieldSpot, FieldError> {
        let Some(row) = self.lines.get(line).filter(|_| !self.edit.text().is_empty()) else {
            return Ok(FieldSpot { offset: 0, line: 0, at_glyph: false });
        };
        let area = self.placement.area;
        let x = if self.wraps && self.shape.is_right_to_left(line) { x.min(area.x + area.width) } else { x };
        let local = x - self.lead(*row);
        let offset = self.unit_at(rules, line, self.shape.byte_at(line, local))?;
        let glyph = FieldSpot { offset, line, at_glyph: true };
        if matches!(self.bytes, FieldBytes::Secure { .. }) {
            return Ok(glyph);
        }
        let distance = |place: &Place| (place.x - local).abs();
        let places = self.shape.caret_places(line);
        let Some((places, nearest)) = places.as_ref().and_then(|places| {
            let nearest = places.places().iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
            Some((places, nearest))
        }) else {
            return Ok(glyph);
        };
        if distance(nearest) + 0.5 >= (self.shape.glyph_x(line, self.byte(offset)) - local).abs() {
            return Ok(glyph);
        }
        let is_near = places.place(offset).is_some_and(|place| distance(&place) <= distance(nearest) + 0.5);
        Ok(FieldSpot { offset: if is_near { offset } else { nearest.unit }, line, at_glyph: false })
    }

    fn row_at(&self, offset: usize) -> usize {
        self.line_for(offset, self.byte(offset), self.spot.filter(|spot| spot.offset == offset))
    }

    fn contents(&self, row: usize) -> Option<std::ops::Range<usize>> {
        match self.bytes {
            FieldBytes::Plain { prefix } => content(self.edit.text(), prefix, self.lines, row),
            FieldBytes::Secure { .. } => None,
        }
    }

    fn continues(&self, row: usize) -> bool {
        let Some(next) = self.lines.get(row + 1) else { return false };
        let FieldBytes::Plain { prefix } = self.bytes else { return false };
        !self.edit.text().get(..next.start.saturating_sub(prefix)).is_some_and(|text| text.ends_with(super::field_label::LINE_BREAKS))
    }

    pub fn direction_at(&self, offset: usize) -> bool {
        matches!(self.bytes, FieldBytes::Plain { .. }) && !self.edit.text().is_empty() && self.shape.is_right_to_left(self.row_at(offset))
    }

    pub fn edge(&self, offset: usize, end: bool) -> FieldSpot {
        let line = self.row_at(offset);
        let index = if self.lines.len() <= 1 {
            if end { self.edit.length() } else { 0 }
        } else if let FieldBytes::Secure { grapheme_ends } = self.bytes {
            let row = self.lines[line];
            secure_unit(grapheme_ends, if end { row.end } else { row.start })
        } else {
            self.contents(line).map_or(offset, |bytes| self.edit.utf16_for_byte(if end { bytes.end } else { bytes.start }))
        };
        FieldSpot { offset: index, line, at_glyph: false }
    }

    pub fn vertical(&self, rules: &impl Characters, offset: usize, shift: i64, column: Option<f64>) -> Result<(FieldSpot, Option<f64>), FieldError> {
        let line = self.row_at(offset);
        let target = (line as i64).saturating_add(shift).clamp(0, self.lines.len().saturating_sub(1) as i64) as usize;
        if line == target {
            let offset = if shift < 0 { 0 } else { self.edit.length() };
            return Ok((FieldSpot { offset, line, at_glyph: false }, None));
        }
        let x = column.unwrap_or_else(|| self.caret(offset, None).x);
        Ok((self.spot_on(rules, target, x)?, Some(x)))
    }

    pub fn beside(&self, rules: &impl Characters, offset: usize, right: bool) -> Result<Option<FieldSpot>, FieldError> {
        let FieldBytes::Plain { prefix } = self.bytes else { return Ok(None) };
        if self.edit.text().is_empty() { return Ok(None); }
        let first = self.row_at(offset);
        let held = self.spot.filter(|spot| spot.offset == offset && spot.line == first);
        let mut line = first;
        for _ in 0..self.lines.len() {
            let forward = right != self.shape.is_right_to_left(line);
            let next = if let Some(places) = self.shape.caret_places(line) {
                if line != first {
                    if right { places.stops().first() } else { places.stops().last() }.map(|s| s.unit)
                } else {
                    let unit = (!held.is_some_and(|s| s.at_glyph)).then_some(offset);
                    let x = unit.and_then(|i| places.place(i)).map_or_else(|| self.shape.glyph_x(line, self.byte(offset)), |p| p.x);
                    places.stop(unit, x, right).map(|p| p.unit)
                }
            } else if let Some(bytes) = self.contents(line) {
                let shared = self.continues(line) && self.lines[line + 1].start == bytes.end + prefix;
                if line != first {
                    let start = self.edit.utf16_for_byte(bytes.start);
                    let end = self.edit.utf16_for_byte(bytes.end);
                    if start == end && shared { None }
                    else if forward { Some(start) }
                    else { Some(if shared { self.edit.before(rules, end)? } else { end }) }
                } else if bytes.len() > LONGEST_LINE {
                    let step = match self.shape.logical_step(self.edit.snapped(offset), forward) {
                        Some(step) => step,
                        None if forward => self.edit.after(rules, offset)?,
                        None => self.edit.before(rules, offset)?,
                    };
                    let at = self.edit.byte(step);
                    (step != offset && bytes.start <= at && (at < bytes.end || at == bytes.end && !shared)).then_some(step)
                } else { None }
            } else { None };
            if let Some(offset) = next {
                return Ok(Some(FieldSpot { offset, line, at_glyph: false }));
            }
            let Some(next) = adjacent_line(line, self.lines.len(), right, self.edit.text(), |i| self.continues(i), |i| self.shape.is_right_to_left(i)) else {
                return Ok(Some(held.unwrap_or(FieldSpot { offset, line: first, at_glyph: false })));
            };
            line = next;
        }
        Ok(held)
    }

    pub fn character_under(&self, rules: &impl Characters, point: Point, bidirectional: bool) -> Result<usize, FieldError> {
        let hit = self.spot_at(rules, point)?;
        let FieldSpot { line, offset, .. } = hit;
        let Some(row) = self.lines.get(line) else { return Ok(offset) };
        let local = point.x - self.lead(*row);
        let covered = |bytes| {
            let mut found = false;
            self.shape.extents(line, bytes, |edge| found |= local >= *edge.start() && local < *edge.end());
            found
        };
        if bidirectional && let FieldBytes::Plain { prefix } = self.bytes
            && let Some(bytes) = self.contents(line).filter(|s| s.len() <= LONGEST_LINE)
            && let Some(text) = self.edit.text().get(bytes.clone()) {
            let mut start = bytes.start;
            for part in loom_strings::characters(text) {
                let end = start + part.len();
                if covered(prefix + start..prefix + end) { return Ok(self.edit.utf16_for_byte(start)); }
                start = end;
            }
        }
        if offset == 0 { return Ok(0); }
        let before = self.edit.before(rules, offset)?;
        let (start, end) = (self.byte(before), self.byte(offset));
        if start < row.start { return Ok(offset); }
        let near = self.lines.get(line + 1).is_some_and(|row| end >= row.start) || if bidirectional {
            covered(start..end)
        } else {
            local >= self.shape.glyph_x(line, start) && local < self.shape.glyph_x(line, end)
        };
        Ok(if near { before } else { offset })
    }

    pub fn holds_selection(&self, point: Point) -> bool {
        let mut held = false;
        if contains(self.placement.area, point) {
            self.rects(self.edit.selection(), |frame| held |= contains(frame, point));
        }
        held
    }
}

#[cfg(test)]
#[path = "field_spot_tests.rs"]
mod tests;
