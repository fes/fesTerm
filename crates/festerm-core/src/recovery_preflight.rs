//! Allocation-only projection used by the explicitly admitted HOST Compact32 codec.
//!
//! This projection never constructs Terminal/Cell/Vec/String/Value. The caller
//! still owns byte admission, decoder scratch policy and end-of-input checks; JSON
//! scratch for escaped strings can allocate BEFORE a string visitor is called.
//! A successful projection is not semantic validation or a literal RSS quota.
use crate::{cell::HISTORY_CELL_CHARGE, history::checked_compact_line_charge, Cell, LogicalLine};
use serde::{
    de::{self, DeserializeSeed, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor},
    Deserializer,
};
use std::fmt;

/// Fixed local HOST policy plus the separately retained measurement constructor.
///
/// Public exposure permits an existing measurement fixture to call this projection.
/// Callers cannot construct arbitrary limits from untrusted snapshot fields.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct RecoveryAllocationLimits {
    columns: usize,
    rows: usize,
    history: usize,
    // Policy admission is independent of terminal semantic validity.
    link: usize,
    storage: usize,
}
impl RecoveryAllocationLimits {
    /// Fixed HOST Compact32 allocation projection policy. The estimate excludes
    /// input, JSON scratch, allocator overhead and frontend/renderer memory.
    pub const fn host_compact() -> Self {
        Self {
            columns: 512,
            rows: 128,
            history: 8 * 1024 * 1024,
            link: 3 * 2048,
            storage: 64 * 1024 * 1024,
        }
    }

    /// The provisional512x128/8MiB-history measurement profile only.
    ///
    /// Link6144, completed-action payload bounds and the estimated history envelope
    /// remain experimental policies requiring review, not existing invariants.
    pub const fn measurement_candidate() -> Self {
        Self {
            columns: 512,
            rows: 128,
            history: 8 * 1024 * 1024,
            link: 3 * 2048,
            storage: usize::MAX,
        }
    }
}
type Limits = RecoveryAllocationLimits;
#[cfg(test)]
const SPIKE: Limits = Limits::measurement_candidate();
// Title admission and semantic validation retain at most256 Unicode scalars.
// Each scalar needs at most four UTF-8 bytes.
const TITLE_ALLOCATION_BYTES: usize = 256 * 4;

/// Copy-only allocation estimates; excludes input bytes, JSON scratch,
/// allocator overhead, frontend models and renderer caches. Never an RSS quota.
#[doc(hidden)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RecoveryAllocationCharges {
    // Estimated storage charges include geometric growth, Arc headers and
    // validation's temporary row-origin deque. Allocator metadata is excluded.
    storage: usize,
    observed_history: usize,
    logical_history: usize,
}
fn add<E: de::Error>(a: &mut usize, b: usize) -> Result<(), E> {
    *a = a
        .checked_add(b)
        .ok_or_else(|| E::custom("preflight arithmetic overflow"))?;
    Ok(())
}
fn mul<E: de::Error>(a: usize, b: usize) -> Result<usize, E> {
    a.checked_mul(b)
        .ok_or_else(|| E::custom("preflight arithmetic overflow"))
}
type Budget = RecoveryAllocationCharges;
impl RecoveryAllocationCharges {
    pub const fn estimated_storage_bytes(self) -> usize {
        self.storage
    }
    pub const fn observed_history_storage_bytes(self) -> usize {
        self.observed_history
    }
    pub const fn logical_history_charge_bytes(self) -> usize {
        self.logical_history
    }
}
impl Budget {
    fn charge<E: de::Error>(
        &mut self,
        bytes: usize,
        history: bool,
        limits: Limits,
    ) -> Result<(), E> {
        add::<E>(&mut self.storage, bytes)?;
        if self.storage > limits.storage {
            return Err(E::custom("preflight estimated storage envelope"));
        }
        if history {
            add::<E>(&mut self.observed_history, bytes)?;
            if self.observed_history > mul::<E>(limits.history, 4)? {
                return Err(E::custom("preflight history storage envelope"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Node {
    Terminal,
    Buffer,
    Screen,
    Dimensions,
    History,
    Line,
    Cell,
    Parser,
    ColorReport,
}
#[derive(Default)]
struct Summary {
    columns: usize,
    rows: usize,
    cells: usize,
    occupied: usize,
    dirty: usize,
    wrapped: usize,
    indices: usize,
    lines: usize,
    cell_capacity: usize,
    row_capacity: usize,
    text: usize,
    text_capacity: usize,
    link: usize,
    owned: usize,
    tabs: usize,
}
struct Shape<'a> {
    node: Node,
    budget: &'a mut Budget,
    limits: Limits,
    history: bool,
}
impl<'de> DeserializeSeed<'de> for Shape<'_> {
    type Value = Summary;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Summary, D::Error> {
        d.deserialize_map(self)
    }
}
// Only allocation-bearing field names are recognized. Other fields continue
// through the bounded skip; normal Deserialize owns their types/duplicates.
#[derive(Clone, Copy)]
enum Key {
    Known(u8),
    Other,
}
const NAMES: &[&str] = &[
    "primary",
    "alternate",
    "screen",
    "dimensions",
    "columns",
    "rows",
    "cell_count",
    "cells",
    "occupied_cells",
    "dirty_rows",
    "soft_wrapped_rows",
    "occupied_columns",
    "tab_stops",
    "title",
    "current_hyperlink",
    "reply_queue",
    "input_queue",
    "scrollback",
    "lines",
    "row_ends",
    "cell_capacity",
    "row_end_capacity",
    "physical_rows",
    "charged_bytes",
    "cell_owned_bytes",
    "line_row_starts",
    "limit_bytes",
    "parser",
    "string_payload",
    "osc_action",
    "dcs_action",
    "text",
    "text_capacity_bytes",
    "hyperlink",
    "queries",
];
struct KeyVisitor;
impl<'de> Visitor<'de> for KeyVisitor {
    type Value = Key;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("field name")
    }
    fn visit_str<E: de::Error>(self, s: &str) -> Result<Key, E> {
        Ok(NAMES
            .iter()
            .position(|n| *n == s)
            .map_or(Key::Other, |i| Key::Known(i as u8)))
    }
}
impl<'de> de::Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_identifier(KeyVisitor)
    }
}
impl<'de> Visitor<'de> for Shape<'_> {
    type Value = Summary;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("allocation-bearing object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Summary, A::Error> {
        let mut s = Summary::default();
        let mut seen = 0u64;
        while let Some(key) = map.next_key::<Key>()? {
            let name = match key {
                Key::Known(i) => NAMES[usize::from(i)],
                Key::Other => "",
            };
            let recognized = matches!(
                (self.node, name),
                (
                    Node::Terminal,
                    "primary"
                        | "alternate"
                        | "tab_stops"
                        | "title"
                        | "current_hyperlink"
                        | "reply_queue"
                        | "input_queue"
                        | "scrollback"
                        | "parser"
                ) | (Node::Buffer, "screen")
                    | (
                        Node::Screen,
                        "dimensions"
                            | "cells"
                            | "occupied_cells"
                            | "dirty_rows"
                            | "soft_wrapped_rows"
                            | "occupied_columns"
                    )
                    | (Node::Dimensions, "columns" | "rows" | "cell_count")
                    | (
                        Node::History,
                        "lines" | "line_row_starts" | "limit_bytes" | "charged_bytes"
                    )
                    | (
                        Node::Line,
                        "cells"
                            | "row_ends"
                            | "cell_capacity"
                            | "row_end_capacity"
                            | "physical_rows"
                            | "charged_bytes"
                            | "cell_owned_bytes"
                    )
                    | (Node::Cell, "text" | "text_capacity_bytes" | "hyperlink")
                    | (Node::Parser, "string_payload" | "osc_action" | "dcs_action")
                    | (Node::ColorReport, "queries")
            );
            if !recognized {
                map.next_value::<de::IgnoredAny>()?;
                continue;
            }
            if let Key::Known(i) = key {
                let bit = 1u64 << i;
                if seen & bit != 0 {
                    return Err(de::Error::custom("duplicate projected field"));
                }
                seen |= bit;
            }
            let max_cells = mul::<A::Error>(self.limits.columns, self.limits.rows)?;
            match (self.node, name) {
                (Node::Terminal, "primary") => {
                    let t = map.next_value_seed(Shape {
                        node: Node::Buffer,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    })?;
                    s.columns = t.columns;
                    s.rows = t.rows;
                }
                (Node::Terminal, "alternate") => {
                    map.next_value_seed(Optional(Shape {
                        node: Node::Buffer,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    }))?;
                }
                (Node::Terminal, "scrollback") => {
                    map.next_value_seed(Shape {
                        node: Node::History,
                        budget: self.budget,
                        limits: self.limits,
                        history: true,
                    })?;
                }
                (Node::Terminal, "parser") => {
                    map.next_value_seed(Shape {
                        node: Node::Parser,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    })?;
                }
                (Node::Buffer, "screen") => {
                    s = map.next_value_seed(Shape {
                        node: Node::Screen,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    })?;
                }
                (Node::Screen, "dimensions") => {
                    let d = map.next_value_seed(Shape {
                        node: Node::Dimensions,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    })?;
                    s.columns = d.columns;
                    s.rows = d.rows;
                }
                (Node::Dimensions, "columns") => s.columns = map.next_value()?,
                (Node::Dimensions, "rows") => s.rows = map.next_value()?,
                (Node::Dimensions, "cell_count") => {
                    let n: usize = map.next_value()?;
                    if n > max_cells {
                        return Err(de::Error::custom("preflight cell count"));
                    }
                }
                (Node::Screen | Node::Line, "cells") => {
                    let cap = if self.history {
                        self.limits.history / HISTORY_CELL_CHARGE
                    } else {
                        max_cells
                    };
                    let t = map.next_value_seed(Sequence {
                        kind: Items::Cells,
                        max: cap,
                        budget: self.budget,
                        limits: self.limits,
                        history: self.history,
                    })?;
                    s.cells = t.cells;
                    s.owned = t.owned;
                }
                (Node::History, "lines") => {
                    let t = map.next_value_seed(Sequence {
                        kind: Items::Lines,
                        max: self.limits.history / size_of::<LogicalLine>(),
                        budget: self.budget,
                        limits: self.limits,
                        history: true,
                    })?;
                    s.lines = t.cells;
                }
                (Node::Screen, "occupied_cells") => {
                    s.occupied = map
                        .next_value_seed(Sequence {
                            kind: Items::Scalar,
                            max: max_cells,
                            budget: self.budget,
                            limits: self.limits,
                            history: false,
                        })?
                        .cells
                }
                (Node::Screen, "dirty_rows" | "soft_wrapped_rows" | "occupied_columns") => {
                    let n = map
                        .next_value_seed(Sequence {
                            kind: Items::Scalar,
                            max: self.limits.rows,
                            budget: self.budget,
                            limits: self.limits,
                            history: false,
                        })?
                        .cells;
                    match name {
                        "dirty_rows" => s.dirty = n,
                        "soft_wrapped_rows" => s.wrapped = n,
                        _ => s.indices = n,
                    }
                }
                (Node::Terminal, "tab_stops") => {
                    s.tabs = map
                        .next_value_seed(Sequence {
                            kind: Items::Scalar,
                            max: self.limits.columns,
                            budget: self.budget,
                            limits: self.limits,
                            history: false,
                        })?
                        .cells
                }
                (Node::Terminal, "reply_queue" | "input_queue") => {
                    map.next_value_seed(Sequence {
                        kind: Items::Scalar,
                        max: 0,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    })?;
                }
                (Node::Parser, "string_payload") => {
                    map.next_value_seed(Sequence {
                        kind: Items::Scalar,
                        max: crate::MAX_STRING_BYTES,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    })?;
                }
                (Node::Parser, "osc_action" | "dcs_action") => {
                    map.next_value_seed(Action {
                        osc: name == "osc_action",
                        budget: self.budget,
                        limits: self.limits,
                    })?;
                }
                (Node::ColorReport, "queries") => {
                    // Every runtime query consumes input within MAX_STRING_BYTES.
                    // This loose allocation bound also admits synthetic reports
                    // above the parser's smaller runtime query-count policy.
                    map.next_value_seed(Sequence {
                        kind: Items::Scalar,
                        max: crate::MAX_STRING_BYTES,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    })?;
                }
                (Node::Terminal, "title") => {
                    let n = map.next_value_seed(Text(TITLE_ALLOCATION_BYTES))?;
                    self.budget
                        .charge::<A::Error>(mul::<A::Error>(n, 2)?, false, self.limits)?;
                }
                (Node::Terminal, "current_hyperlink") | (Node::Cell, "hyperlink") => {
                    let n = map.next_value_seed(OptionalText(self.limits.link))?;
                    if let Some(n) = n {
                        self.budget.charge::<A::Error>(
                            mul::<A::Error>(n, 2)?
                                .checked_add(2 * size_of::<usize>())
                                .ok_or_else(|| de::Error::custom("preflight overflow"))?,
                            self.history,
                            self.limits,
                        )?;
                        s.link = n;
                    }
                }
                (Node::Cell, "text") => {
                    s.text = map.next_value_seed(Text(crate::unicode::MAX_GRAPHEME_BYTES))?
                }
                (Node::Cell, "text_capacity_bytes") => s.text_capacity = map.next_value()?,
                (Node::Line, "cell_capacity") => s.cell_capacity = map.next_value()?,
                (Node::Line, "row_end_capacity") => s.row_capacity = map.next_value()?,
                (Node::Line, "row_ends") | (Node::History, "line_row_starts") => {
                    s.indices = map
                        .next_value_seed(Sequence {
                            kind: Items::Scalar,
                            max: self.limits.history / size_of::<usize>(),
                            budget: self.budget,
                            limits: self.limits,
                            history: true,
                        })?
                        .cells;
                    // VecDeque row origins plus validator expected_starts copy.
                    if self.node == Node::History {
                        self.budget.charge::<A::Error>(
                            mul::<A::Error>(s.indices, 2 * size_of::<u64>())?,
                            true,
                            self.limits,
                        )?;
                    }
                }
                (Node::Line, "physical_rows" | "charged_bytes" | "cell_owned_bytes")
                | (Node::History, "charged_bytes" | "limit_bytes") => {
                    let n: usize = map.next_value()?;
                    // Declaration alone does not allocate; original semantic/host
                    // policy retains authority over limit_bytes.
                    if name != "limit_bytes" && n > self.limits.history {
                        return Err(de::Error::custom("preflight history metadata"));
                    }
                }
                _ => unreachable!("recognized allocation field"),
            }
        }
        match self.node {
            Node::Dimensions => {
                if s.columns < 2
                    || s.columns > self.limits.columns
                    || s.rows == 0
                    || s.rows > self.limits.rows
                {
                    return Err(de::Error::custom("preflight geometry"));
                }
            }
            Node::Screen => {
                let n = mul::<A::Error>(s.columns, s.rows)?;
                if s.cells > n
                    || s.occupied > n
                    || s.dirty > s.rows
                    || s.wrapped > s.rows
                    || s.indices > s.rows
                {
                    return Err(de::Error::custom("preflight screen arrays"));
                }
            }
            Node::Terminal => {
                if s.tabs > s.columns {
                    return Err(de::Error::custom("preflight tab stops"));
                }
            }
            Node::Cell => {
                if s.text_capacity < s.text
                    || s.text_capacity > crate::cell::MAX_CELL_TEXT_CAPACITY_BYTES
                {
                    return Err(de::Error::custom("preflight text capacity"));
                }
                self.budget.charge::<A::Error>(
                    mul::<A::Error>(
                        s.text_capacity.max(size_of::<compact_str::CompactString>()),
                        2,
                    )?,
                    self.history,
                    self.limits,
                )?;
                s.owned = s
                    .text_capacity
                    .checked_add(s.link)
                    .ok_or_else(|| de::Error::custom("preflight owned overflow"))?;
            }
            Node::Line => {
                let c = s.cell_capacity.max(s.cells);
                let r = s.row_capacity.max(s.indices);
                let charge = checked_compact_line_charge(c, r, s.owned)
                    .ok_or_else(|| de::Error::custom("preflight history charge overflow"))?;
                add::<A::Error>(&mut self.budget.logical_history, charge)?;
                if self.budget.logical_history > self.limits.history {
                    return Err(de::Error::custom("preflight logical history envelope"));
                }
                // Recorded reserve targets are independent of observed serde Vec growth.
                let reserves = mul::<A::Error>(c, HISTORY_CELL_CHARGE)?
                    .checked_add(mul::<A::Error>(r, size_of::<usize>())?)
                    .ok_or_else(|| de::Error::custom("preflight reserve overflow"))?;
                self.budget
                    .charge::<A::Error>(reserves, true, self.limits)?;
            }
            Node::History if s.indices > s.lines => {
                return Err(de::Error::custom("preflight history index count"));
            }
            _ => {}
        }
        Ok(s)
    }
}

#[derive(Clone, Copy)]
enum Items {
    Cells,
    Lines,
    Scalar,
}
struct Sequence<'a> {
    kind: Items,
    max: usize,
    budget: &'a mut Budget,
    limits: Limits,
    history: bool,
}
impl<'de> DeserializeSeed<'de> for Sequence<'_> {
    type Value = Summary;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Summary, D::Error> {
        d.deserialize_seq(self)
    }
}
impl<'de> Visitor<'de> for Sequence<'_> {
    type Value = Summary;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("bounded array")
    }
    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<Summary, A::Error> {
        let mut s = Summary::default();
        // No size_hint reserve. Entry seed checks BEFORE decoding the next item.
        while let Some(owned) = seq.next_element_seed(Entry {
            sequence: &mut self,
            count: s.cells,
        })? {
            add::<A::Error>(&mut s.cells, 1)?;
            add::<A::Error>(&mut s.owned, owned)?;
        }
        Ok(s)
    }
}
struct Entry<'a, 'b> {
    sequence: &'a mut Sequence<'b>,
    count: usize,
}
// Mutable budget access needs a short reborrow for each element.
impl<'de> DeserializeSeed<'de> for Entry<'_, '_> {
    type Value = usize;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<usize, D::Error> {
        let q = self.sequence;
        if self.count >= q.max {
            return Err(de::Error::custom("preflight array element limit"));
        }
        let bytes = match q.kind {
            Items::Cells => size_of::<Cell>() * 2,
            Items::Lines => size_of::<LogicalLine>() * 2,
            Items::Scalar => size_of::<usize>() * 2,
        };
        q.budget.charge::<D::Error>(bytes, q.history, q.limits)?;
        match q.kind {
            Items::Cells => Shape {
                node: Node::Cell,
                budget: q.budget,
                limits: q.limits,
                history: q.history,
            }
            .deserialize(d)
            .map(|s| s.owned),
            Items::Lines => Shape {
                node: Node::Line,
                budget: q.budget,
                limits: q.limits,
                history: true,
            }
            .deserialize(d)
            .map(|_| 0),
            Items::Scalar => <de::IgnoredAny as de::Deserialize>::deserialize(d).map(|_| 0),
        }
    }
}
// Observe only allocating action payloads. Normal Deserialize still owns color
// query/scalar/terminator semantics and required fields. Completed actions are
// not required to be None: supported synthetic snapshots can retain them.
const ACTION_NAMES: &[&str] = &[
    "SetTitle",
    "SetHyperlink",
    "ReportColors",
    "RequestStatusString",
];
enum ActionName {
    Title,
    Hyperlink,
    Colors,
    Status,
}
impl<'de> de::Deserialize<'de> for ActionName {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Name;
        impl<'de> Visitor<'de> for Name {
            type Value = ActionName;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("parser action variant")
            }
            fn visit_str<E: de::Error>(self, name: &str) -> Result<ActionName, E> {
                match name {
                    "SetTitle" => Ok(ActionName::Title),
                    "SetHyperlink" => Ok(ActionName::Hyperlink),
                    "ReportColors" => Ok(ActionName::Colors),
                    "RequestStatusString" => Ok(ActionName::Status),
                    _ => Err(E::unknown_variant(name, ACTION_NAMES)),
                }
            }
        }
        d.deserialize_identifier(Name)
    }
}
struct Action<'a> {
    osc: bool,
    budget: &'a mut Budget,
    limits: Limits,
}
impl<'de> DeserializeSeed<'de> for Action<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_option(self)
    }
}
impl<'de> Visitor<'de> for Action<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("optional allocation-bearing parser action")
    }
    fn visit_none<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_enum("ParserAction", ACTION_NAMES, self)
    }
    fn visit_enum<A: EnumAccess<'de>>(self, action: A) -> Result<(), A::Error> {
        let (name, variant) = action.variant::<ActionName>()?;
        match name {
            ActionName::Title if self.osc => {
                let n = variant.newtype_variant_seed(Text(TITLE_ALLOCATION_BYTES))?;
                self.budget
                    .charge::<A::Error>(mul::<A::Error>(n, 2)?, false, self.limits)?;
            }
            ActionName::Hyperlink if self.osc => {
                if let Some(n) = variant.newtype_variant_seed(OptionalText(self.limits.link))? {
                    let bytes = mul::<A::Error>(n, 2)?
                        .checked_add(2 * size_of::<usize>())
                        .ok_or_else(|| de::Error::custom("preflight action link overflow"))?;
                    self.budget.charge::<A::Error>(bytes, false, self.limits)?;
                }
            }
            ActionName::Colors if self.osc => {
                variant.struct_variant(
                    &["queries", "terminator"],
                    ColorReport(Shape {
                        node: Node::ColorReport,
                        budget: self.budget,
                        limits: self.limits,
                        history: false,
                    }),
                )?;
            }
            ActionName::Status if !self.osc => {
                variant.newtype_variant_seed(Sequence {
                    kind: Items::Scalar,
                    max: crate::MAX_STRING_BYTES,
                    budget: self.budget,
                    limits: self.limits,
                    history: false,
                })?;
            }
            _ => return Err(de::Error::custom("unexpected parser action variant")),
        }
        Ok(())
    }
}
struct ColorReport<'a>(Shape<'a>);
impl<'de> Visitor<'de> for ColorReport<'_> {
    type Value = Summary;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("color report allocation fields")
    }
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Summary, A::Error> {
        self.0.visit_map(map)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Summary, A::Error> {
        // serde also permits a positional representation of a struct variant.
        // Only the first field allocates; normal Deserialize owns its required
        // fields, terminator and exact sequence arity.
        let _ = seq.next_element_seed(Sequence {
            kind: Items::Scalar,
            max: crate::MAX_STRING_BYTES,
            budget: self.0.budget,
            limits: self.0.limits,
            history: false,
        })?;
        while seq.next_element::<de::IgnoredAny>()?.is_some() {}
        Ok(Summary::default())
    }
}
struct Text(usize);
impl<'de> DeserializeSeed<'de> for Text {
    type Value = usize;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<usize, D::Error> {
        d.deserialize_str(self)
    }
}
impl<'de> Visitor<'de> for Text {
    type Value = usize;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("bounded string")
    }
    fn visit_str<E: de::Error>(self, s: &str) -> Result<usize, E> {
        if s.len() > self.0 {
            Err(E::custom("preflight string policy"))
        } else {
            Ok(s.len())
        }
    }
}
struct OptionalText(usize);
impl<'de> DeserializeSeed<'de> for OptionalText {
    type Value = Option<usize>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_option(self)
    }
}
impl<'de> Visitor<'de> for OptionalText {
    type Value = Option<usize>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("optional bounded string")
    }
    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        Text(self.0).deserialize(d).map(Some)
    }
}
struct Optional<'a>(Shape<'a>);
impl<'de> DeserializeSeed<'de> for Optional<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_option(self)
    }
}
impl<'de> Visitor<'de> for Optional<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("optional buffer")
    }
    fn visit_none<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        self.0.deserialize(d).map(drop)
    }
}
// Unknown values use the same ignore contract as normal derived structs.
// In locked serde_json this is iterative/frame-bounded scratch, NOT the normal
// recursion limiter. The caller must measure/own that scratch and byte admission.

/// Allocation-shape pass for self-describing map deserializers.
///
/// The HOST Compact32 route invokes this before model allocation. The caller must admit
/// encoded bytes first, check the JSON end-of-input, then drop its deserializer
/// scratch BEFORE decoding one Terminal. Normal Deserialize/semantic validation
/// and resource checks remain mandatory before restoring recorded capacities.
/// Success neither grants adoption nor proves semantic validity, compatibility,
/// a literal allocation/RSS bound or a deadline. The fixed caller policy is separate.
#[doc(hidden)]
pub fn preflight_recovery_snapshot_allocations<'de, D: Deserializer<'de>>(
    deserializer: D,
    limits: RecoveryAllocationLimits,
) -> Result<RecoveryAllocationCharges, D::Error> {
    preflight(deserializer, limits)
}

fn preflight<'de, D: Deserializer<'de>>(d: D, limits: Limits) -> Result<Budget, D::Error> {
    let mut budget = Budget::default();
    Shape {
        node: Node::Terminal,
        budget: &mut budget,
        limits,
        history: false,
    }
    .deserialize(d)?;
    Ok(budget)
}

#[cfg(test)]
mod tests;
