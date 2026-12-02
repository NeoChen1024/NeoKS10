//! The comparison of the core with the model: each field of the record of
//! a microcycle, as `tb/ks10/tb_ks10.cpp` compares them, and the check
//! that the model has a device effect only at a device stop of the core
//! (docs/pl-core.md, decision 50).

use ks10_core_uop::ucycle::UCycle;

/// The compared fields of a record, with their names. The fields of the
/// log of the I/O cycles are not here: the session compares the requests
/// of the core and the answers of the PS with them. The fields of the log
/// of the devices are not here either: the session compares them with the
/// effects of the PS at a device stop, and [`device_effect`] requires
/// none at another microcycle. The ticks are not here: the core does not count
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

/// A device effect of the model in the microcycle `u`, at which the core
/// did not stop for a device (decision 54, the effect check): an event
/// (INT 10, APR flag 29), a device write, or a change of the bus requests.
/// `r` is BUS_REQ of the core. After an I/O cycle of the word, the requests
/// before the devices are those of the I/O cycle (`io_bus_req`), and they
/// must not change after it. A tick of the time base is not a device
/// event (`UCycle::tick`).
pub fn device_effect(u: &UCycle, r: u32) -> Option<String> {
    let io = u.io & (1 | 1 << 16) != 0;
    let requests = if io {
        u.bus_req != u.io_bus_req
    } else {
        u.io_bus_req != r || u.bus_req != r
    };
    (u.events != 0 || u.device_writes != 0 || requests).then(|| {
        format!(
            "events {:o}, device writes {}, requests {:03o} before the devices and {:03o} after, BUS_REQ {r:03o}",
            u.events, u.device_writes, u.io_bus_req, u.bus_req
        )
    })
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
    fn device_effects() {
        let mut u = UCycle::default();
        assert!(device_effect(&u, 0).is_none());
        u.events = 1;
        assert!(device_effect(&u, 0).is_some());
        let u = UCycle {
            device_writes: 1,
            ..UCycle::default()
        };
        assert!(device_effect(&u, 0).is_some());
        // The requests must stay those of BUS_REQ.
        let u = UCycle {
            io_bus_req: 0o100,
            bus_req: 0o100,
            ..UCycle::default()
        };
        assert!(device_effect(&u, 0).is_some());
        assert!(device_effect(&u, 0o100).is_none());
        // After an I/O cycle, the requests of the I/O cycle hold.
        let u = UCycle {
            io: 0o601,
            io_word: W36::wrap(5),
            io_bus_req: 0o40,
            bus_req: 0o40,
            ..UCycle::default()
        };
        assert!(device_effect(&u, 0).is_none());
        let u = UCycle { bus_req: 0, ..u };
        assert!(device_effect(&u, 0).is_some());
    }
}
