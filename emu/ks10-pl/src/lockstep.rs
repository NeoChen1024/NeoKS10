//! The comparison of the core with the model: each field of the record of
//! a microcycle, as `tb/ks10/tb_ks10.cpp` compares them, and the check
//! that a microcycle of the model stays in the scope of step R2d.

use ks10_core_uop::ucycle::UCycle;

/// The compared fields of a record, with their names. The fields of the
/// log of the I/O cycles are not here: the session compares the requests
/// of the core and the answers of the PS with them. The fields of the log
/// of the devices are not here either: [`in_scope`] requires them to be 0
/// in the model. The ticks are not here: the core does not count
/// them (docs/pl-core.md, decision 38). E603 has its bits 0 to 4; bits 9 to
/// 12 of the record of the model are always 1 (decision 30).
pub fn fields(u: &UCycle) -> Vec<(String, u64)> {
    let mut v = vec![
        ("cycles".to_string(), u.cycles),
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
        ("bus".to_string(), u.bus.into()),
        ("writes".to_string(), u.writes.into()),
        ("ram_address".to_string(), u.ram_address.into()),
        ("mem_address".to_string(), u.mem_address.into()),
        ("ram_word".to_string(), u.ram_word.get()),
        ("csl".to_string(), u.csl.into()),
        ("latches".to_string(), u.latches.into()),
        ("e603".to_string(), (u.e603 & 0o37).into()),
    ]);
    v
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
    Ok(())
}

/// The microcycle of the model stays in the scope of step R2d: no device
/// event, no bus request and no device write (step R2e). The I/O cycles
/// are in the scope. A tick of the time base of the model is not a device
/// event (`UCycle::tick`).
pub fn in_scope(u: &UCycle) -> Result<(), String> {
    if u.events != 0 || u.bus_req != 0 || u.device_writes != 0 {
        return Err(format!(
            "the model has device events (events {:o} bus requests {:o} device writes {})",
            u.events, u.bus_req, u.device_writes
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
        // Each of E603 bits 0 to 4 counts; bits 9 to 12 of the model do not.
        for bit in 0..5 {
            let mut b = a;
            b.e603 = 1 << bit;
            assert_eq!(compare(&a, &b).unwrap_err().field, "e603");
        }
        let mut m = a;
        m.e603 = 0o36 << 8;
        assert!(compare(&m, &a).is_ok());
        // The ticks do not count.
        let mut b = a;
        b.ticks = 7;
        assert!(compare(&a, &b).is_ok());
    }

    // The bus state (I/O LATCH, its copy, a pending read) counts.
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
        // An I/O cycle is in the scope of step R2d.
        let u = UCycle {
            io: 0o601,
            io_word: W36::wrap(5),
            ..UCycle::default()
        };
        assert!(in_scope(&u).is_ok());
    }
}
