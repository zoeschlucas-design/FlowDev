// Private Flow ABI. Arguments are pushed left to right. RAX carries the
// result. R14D counts active calls and R15D tracks inherited VM depth.
use super::*;

impl Emitter {
    pub(super) fn call(&mut self, name: &str, args: &[Expr]) -> Res<()> {
        self.emit(&[0x41, 0x83, 0xfe, 64]); // cmp r14d,64 before argument evaluation
        self.trap(0x83, 5);
        let saved = if self.optimize { self.live.min(3) } else { 0 };
        for i in 0..saved {
            self.emit(&[0x41, 0x51 + i as u8]);
        }
        for arg in args {
            self.expr(arg)?;
            self.emit(&[0x50]);
        }
        self.emit(&[0x41, 0xff, 0xc6, 0x41, 0x81, 0xc7]);
        self.word(self.depth);
        let site = self.branch(&[0xe8]);
        self.calls.push((site, name.to_owned()));
        self.emit(&[0x41, 0xff, 0xce, 0x41, 0x81, 0xef]);
        self.word(self.depth);
        if !args.is_empty() {
            self.emit(&[0x48, 0x81, 0xc4]);
            self.word((8 * args.len()) as i32);
        }
        for i in (0..saved).rev() {
            self.emit(&[0x41, 0x59 + i as u8]);
        }
        Ok(())
    }

    pub(super) fn definitions(&mut self, program: &Program) -> Res<()> {
        let mut entries = HashMap::new();
        self.in_definition = true;
        for name in &program.order {
            let def = &program.defs[name];
            if def
                .params
                .iter()
                .map(|p| p.1.clone())
                .chain(def.result.clone())
                .any(|t| !matches!(t, Ty::Whole | Ty::Boolean))
            {
                return Err(unsupported(def.p, "non-scalar parameters or results"));
            }
            entries.insert(name, self.code.len());
            self.vars.clear();
            self.slots = 0;
            for (i, (param, _)) in def.params.iter().rev().enumerate() {
                self.vars.insert(param.clone(), 16 + 8 * i as i32);
            }
            // Save caller frame. Align independently of argument/spill count
            // so Win64 imports always have aligned shadow space.
            self.emit(&[
                0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xe4, 0xf0, 0x48, 0x81, 0xec,
            ]);
            self.word(self.frame_bytes());
            self.block(&def.body)?;
            self.emit(&[0xc9, 0xc3]); // implicit procedure return
        }
        for (site, name) in std::mem::take(&mut self.calls) {
            self.fix(site, entries[&name]);
        }
        Ok(())
    }
}
