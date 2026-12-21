use edgesolver::{lp_fmt, mps};
#[test]
fn original_caps_survive_all_reported_layouts() {
    for src in [
        include_str!("../specs/review69/probes/control.lp"),
        include_str!("../specs/review69/probes/bound.lp"),
        include_str!("../specs/review69/probes/row.lp"),
        include_str!("../specs/review69/probes/sign.lp"),
        include_str!("../specs/review69/probes/integer.lp"),
    ] {
        for read in [lp_fmt::parse, lp_fmt::parse_for_proof] {
            let p = read(src).unwrap();
            let sol = mps::solve(&p, 0, None);
            assert_eq!(sol.objective, Some(2.), "{src}");
            assert_eq!(sol.decisions["X"], 2.);
        }
    }
}

#[test]
fn equivalent_numeric_and_domain_layouts() {
    for header in ["Such That", "Subject   To", "s.t.", "ST"] {
        for bound in [
            "- 2 <= price <= + 3",
            "3>=price>=-2",
            "price >= -2\n3 >= price",
        ] {
            let src = format!(
                "Max obj: price-2e-1 y + 1\n{header} cap: price\n + 1E+2 y <=\n + 8\nBounds {bound}\n y = 0\nBinary y\nGen price\nEnd"
            );
            let m = lp_fmt::parse(&src).unwrap();
            assert_eq!(m.lp.c, [-1., 0.2]);
            assert_eq!(m.lp.c0, -1.);
            assert_eq!(m.lp.row_val, [1., 100.]);
            assert_eq!(m.lp.uc, [8.]);
            assert_eq!(m.lp.lx, [-2., 0.]);
            assert_eq!(m.lp.ux, [3., 0.]);
            assert_eq!(m.lp.is_int, [true, true]);
        }
    }
}
#[test]
fn no_ignored_unsupported_terms_or_sections() {
    for body in [
        "Bounds X ? 2",
        "Bounds X <= 2 junk",
        "Bounds 0 <= X >= 2",
        "Bounds X <= 1e999",
        "Bounds X >= 1e-999",
        "Bounds X <= NaN",
        "Bounds X <= 2\n X <= 7",
        "Subject To x +",
        "Subject To X <= 2 y",
        "Subject To x <= 5\n loose: X",
        "Subject To X >= 1\n bad: X <= 2 <= 3",
        "SOS\n S1: X",
        "Subject To [ X ^ 2 ] <= 1",
        "Subject To X <= 1\nEnd junk",
        "Subject To X <= 1\nEnd\nx <= 0",
        "Subject To x == 2",
        "General X\nSemi X",
    ] {
        assert!(
            lp_fmt::parse(&format!("Maximize X\n{body}\nEnd")).is_err(),
            "{body}"
        );
    }
    for obj in [
        "x +",
        "x y",
        "x * y",
        "nan x",
        "1e999 x",
        "0.12x",
        "2 x + + y",
        "x + [ y ^ 2 ]",
    ] {
        assert!(lp_fmt::parse(&format!("Min {obj}\nEnd")).is_err(), "{obj}");
    }
}
#[test]
fn refuse_proofs_with_lossy_source_conversions() {
    for expr in ["1.00000000000000001 x", "0.1 x + 0.2 x", "x + 1"] {
        let src = format!("Min {expr}\nSubject To x >= 2\nEnd");
        assert!(lp_fmt::parse(&src).is_ok());
        assert!(lp_fmt::parse_for_proof(&src).is_err());
    }
    assert!(lp_fmt::parse_for_proof("Min 0.1250e+1 x\nSubject To x >= 2\nEnd").is_ok());
}

#[cfg(feature = "vipr")]
#[test]
fn integer_certificate_includes_the_source_cap() {
    let p = lp_fmt::parse_for_proof(include_str!("../specs/review69/probes/integer.lp")).unwrap();
    let (result, cert) = edgesolver::mip::solve_mip_with_vipr(&p.lp, p.integer_obj, 0, None, 500);
    assert_eq!(result.primal_obj, -2.);
    let text = cert.unwrap().export_vipr(&p.lp, p.maximize).unwrap();
    assert!(text.contains(" L 2 1 0 1\n"));
    assert!(text.contains("RTP range 2 2"));
}
