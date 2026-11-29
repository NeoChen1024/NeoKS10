//! The comparison of the core with the model: each field of the record of
//! a microcycle, as `tb/ks10/tb_ks10.cpp` compares them, and the check
//! that a microcycle of the model stays in the scope of step R1.

use ks10_core_uop::ucycle::UCycle;

/// The compared fields of a record, with their names. The fields of the
/// log of the bus and the devices are not here: [`in_scope`] requires them
/// to be 0 in the model. E603 is apart ([`e603_mask`]).
pub fn fields(u: &UCycle) -> Vec<(String, u64)> {
    let mut v = vec![
        ("cycles".to_string(), u.cycles),
        ("ticks".to_string(), u.ticks),
        ("instructions".to_string(), u.instructions),
        ("upc".to_string(), u.upc.into()),
        ("sp".to_string(), u.sp.into()),
    ];
    v.extend((0..16).map(|k| (format!("stack[{k:o}]"), u64::from(u.stack[k]))));
    v.extend((0..16).map(|k| (format!("r[{k:o}]"), u.r[k].get())));
    v.extend([
        ("q".to_string(), u.q.get()),
        ("dp".to_string(), u.dp.get()),
        ("sc".to_string(), u.sc.into()),
        ("fe".to_string(), u.fe.into()),
        ("ir".to_string(), u.ir.into()),
        ("xr".to_string(), u.xr.into()),
        ("blocks".to_string(), u.blocks.into()),
        ("vma".to_string(), u.vma.get()),
        ("vma_flags".to_string(), u.vma_flags.into()),
        ("cycle".to_string(), u.cycle.into()),
        ("mb".to_string(), u.mb.get()),
        ("flags".to_string(), u.flags.into()),
        ("apr_enables".to_string(), u.apr_enables.get()),
        ("apr_flags".to_string(), u.apr_flags.into()),
        ("pi".to_string(), u.pi.get()),
        // The core has no I/O bus in R1: its state is the power-on value 0.
        ("bus".to_string(), u.bus.into()),
        ("writes".to_string(), u.writes.into()),
        ("ram_address".to_string(), u.ram_address.into()),
        ("mem_address".to_string(), u.mem_address.into()),
        ("ram_word".to_string(), u.ram_word.get()),
        ("csl".to_string(), u.csl.into()),
        ("latches".to_string(), u.latches.into()),
    ]);
    v
}

/// The bits of E603 that the model defines: bit 0 always, bits 1 to 4 where
/// bits 9 to 12 of the model record are 1.
pub fn e603_mask(model: &UCycle) -> u32 {
    1 | ((model.e603 >> 8) & 0o36)
}

/// A difference: the field, the value of the model and of the core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub field: String,
    pub model: u64,
    pub core: u64,
}

/// The first field in which `core` differs from `model`.
pub fn compare(model: &UCycle, core: &UCycle) -> Result<(), Difference> {
    for ((name, m), (_, c)) in fields(model).into_iter().zip(fields(core)) {
        if m != c {
            return Err(Difference {
                field: name,
                model: m,
                core: c,
            });
        }
    }
    let mask = e603_mask(model);
    let (m, c) = (model.e603 & mask, core.e603 & mask);
    if m != c {
        return Err(Difference {
            field: "e603".into(),
            model: m.into(),
            core: c.into(),
        });
    }
    Ok(())
}

/// The microcycle of the model stays in the scope of step R1: no I/O cycle,
/// no device event, no bus request and no device write. The model has
/// `wall_clock` set, so it runs no 1 ms clock from the device time.
pub fn in_scope(u: &UCycle) -> Result<(), String> {
    if u.io != 0 || u.io_word.get() != 0 || u.events != 0 || u.bus_req != 0 || u.device_writes != 0
    {
        return Err(format!(
            "the model has I/O or device events (io {:o} events {:o} device writes {})",
            u.io, u.events, u.device_writes
        ));
    }
    Ok(())
}

/// A record in octal, one field after the other, for a report.
pub fn record_text(u: &UCycle) -> String {
    let mut s = String::new();
    for (name, v) in fields(u) {
        s += &format!(" {name}={v:o}");
    }
    s += &format!(" e603={:o}", u.e603);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use ks10_core_uop::alu::W40;
    use pdp10::W36;

    #[test]
    fn each_field_counts() {
        let a = UCycle::default();
        assert!(compare(&a, &a).is_ok());
        let mut b = a;
        b.r[5] = W40::wrap(1);
        assert_eq!(compare(&a, &b).unwrap_err().field, "r[5]");
        let mut b = a;
        b.mb = W36::wrap(0o7);
        assert_eq!(compare(&a, &b).unwrap_err().field, "mb");
        // E603 bit 1 counts only where the model defines it.
        let mut b = a;
        b.e603 = 0b10;
        assert!(compare(&a, &b).is_ok());
        let mut m = a;
        m.e603 = 1 << 9;
        assert_eq!(compare(&m, &b).unwrap_err().field, "e603");
    }

    // The model has an I/O bus state; the core of R1 has none (0).
    #[test]
    fn the_bus_of_the_model_counts() {
        let core = UCycle::default();
        let mut model = core;
        model.bus = 1;
        assert_eq!(compare(&model, &core).unwrap_err().field, "bus");
    }

    #[test]
    fn scope() {
        let mut u = UCycle::default();
        assert!(in_scope(&u).is_ok());
        u.events = 1;
        assert!(in_scope(&u).is_err());
    }
}
