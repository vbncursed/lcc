//! The work loop: frames, stack operators and the jumps of `IF`.

use super::{CYCLE, Evaluator, Item, Memo, Peek};
use crate::ast::ExcelError;
use crate::coerce::{binary, negate, percent, snap_cancellation, to_condition};
use crate::compile::Op;
use crate::funcs;
use crate::model::Model;
use crate::value::Value;

pub(super) enum Step {
    Done(Value),
    Need(u32),
    NeedMany(Vec<u32>),
}

#[derive(Clone, Copy)]
pub(super) struct Frame {
    f: u32,
    pc: usize,
    base: usize,
    started: bool,
}

impl Frame {
    fn new(f: u32) -> Self {
        Self {
            f,
            pc: 0,
            base: 0,
            started: false,
        }
    }
}

impl<'m> Evaluator<'m> {
    /// Marks formula `f` in progress; `false` if it was already evaluated.
    fn begin(&mut self, f: u32) -> bool {
        if !matches!(self.memo[f as usize], Memo::Todo) {
            return false;
        }
        self.memo[f as usize] = Memo::InProgress;
        self.evaluated += 1;
        true
    }

    pub(super) fn force(&mut self, root: u32) {
        let mut work = vec![Frame::new(root)];
        let mut stack: Vec<Item> = Vec::new();
        while let Some(&top) = work.last() {
            let mut frame = top;
            let f = frame.f;
            if !frame.started && !self.begin(f) {
                work.pop();
                continue;
            }
            if !frame.started {
                frame.base = stack.len();
            }
            let step = self.exec(&mut frame, &mut stack);
            let (base, resume) = (
                frame.base,
                Frame {
                    started: true,
                    ..frame
                },
            );
            let top_at = work.len() - 1;
            match step {
                Step::Done(v) => {
                    stack.truncate(base);
                    self.memo[f as usize] = Memo::Done(v);
                    work.pop();
                }
                Step::Need(g) => {
                    work[top_at] = resume;
                    work.push(Frame::new(g));
                }
                Step::NeedMany(gs) => {
                    work[top_at] = resume;
                    work.extend(gs.into_iter().map(Frame::new));
                }
            }
        }
    }

    pub(super) fn pop_value(&self, stack: &mut Vec<Item>) -> Value {
        stack
            .pop()
            .map_or(Value::Error(ExcelError::Value), |i| self.scalar(&i))
    }

    /// Runs the program of `cell` from `*pc`: stack operators and loads in
    /// [`Self::load`] / [`Self::apply`], the jumps of `IF` here.
    fn exec(&mut self, frame: &mut Frame, stack: &mut Vec<Item>) -> Step {
        let model: &'m Model = self.model;
        let ops: &'m [Op] = &model.formulas[frame.f as usize].ops;
        while let Some(op) = ops.get(frame.pc) {
            if let Some(step) = self.step_op(op, frame, stack) {
                return step;
            }
        }
        let v = if stack.len() == frame.base + 1 {
            // A formula never yields "blank": `=B1` with an empty B1 is 0.
            match self.pop_value(stack) {
                Value::Empty => Value::Number(0.0),
                v => v,
            }
        } else {
            Value::Error(ExcelError::Value)
        };
        Step::Done(v)
    }

    /// Executes one op and moves `frame.pc`; `Some` if the formula must suspend.
    fn step_op(&mut self, op: &Op, frame: &mut Frame, stack: &mut Vec<Item>) -> Option<Step> {
        match op {
            Op::Const(_) | Op::Cell { .. } | Op::Range(_) => {
                let suspended = self.load(op, stack);
                if suspended.is_some() {
                    return suspended;
                }
            }
            Op::If { else_pc, end_pc } => match to_condition(&self.pop_value(stack)) {
                Ok(true) => {}
                Ok(false) => {
                    frame.pc = *else_pc;
                    return None;
                }
                Err(e) => {
                    stack.push(Item::V(Value::Error(e)));
                    frame.pc = *end_pc;
                    return None;
                }
            },
            Op::Jump(t) => {
                frame.pc = *t;
                return None;
            }
            _ => self.apply(op, stack),
        }
        frame.pc += 1;
        None
    }

    /// Pushes a constant, a cell or a range; `Some` if a precedent is not
    /// computed yet (the caller must suspend).
    fn load(&mut self, op: &Op, stack: &mut Vec<Item>) -> Option<Step> {
        match op {
            Op::Const(v) => stack.push(Item::V(v.clone())),
            Op::Cell { sheet, col, row } => match self.peek(*sheet, *col, *row) {
                Peek::Ready(v) => stack.push(Item::V(v.clone())),
                Peek::Pending(g) => return Some(Step::Need(g)),
                Peek::Cycle(g) => {
                    self.note_cycle(g);
                    stack.push(Item::V(CYCLE.clone()));
                }
            },
            Op::Range(r) => {
                let r = self.resolve(*r);
                let (pending, cycles, seen) = self.pending_in(&r);
                self.scanned += seen;
                for g in cycles {
                    self.note_cycle(g);
                }
                if !pending.is_empty() {
                    return Some(Step::NeedMany(pending));
                }
                stack.push(Item::Range(r));
            }
            _ => {}
        }
        None
    }

    /// Operators and calls: pops their operands, pushes the result.
    fn apply(&self, op: &Op, stack: &mut Vec<Item>) {
        match op {
            Op::Neg => {
                let v = self.pop_value(stack);
                stack.push(Item::V(negate(&v)));
            }
            Op::Plus => {
                let v = self.pop_value(stack);
                stack.push(Item::V(v));
            }
            Op::Pct => {
                let v = self.pop_value(stack);
                stack.push(Item::V(percent(&v)));
            }
            Op::Bin(b) => {
                let y = self.pop_value(stack);
                let x = self.pop_value(stack);
                stack.push(Item::V(binary(*b, &x, &y)));
            }
            Op::BinFinal(bop) => {
                let y = self.pop_value(stack);
                let x = self.pop_value(stack);
                let res = binary(*bop, &x, &y);
                stack.push(Item::V(snap_cancellation(*bop, &x, &y, res)));
            }
            Op::Call { func, argc } => {
                let at = stack.len().saturating_sub(*argc);
                let r = funcs::call(*func, &stack[at..], self);
                stack.truncate(at);
                stack.push(Item::V(r));
            }
            _ => {}
        }
    }
}
