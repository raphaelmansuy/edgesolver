// Fixed-work replay on the same verified input, outside branch-and-bound.
use edgesolver::{
    Status,
    lp::LinearProgram,
    mip::{MipResult, eval_primal},
};
use std::{collections::HashMap, io::BufRead};
#[path = "../../tmp/87/new.rs"]
mod new;
#[path = "../../tmp/87/old.rs"]
mod old;
fn main() {
    let file = std::env::args().nth(1).unwrap();
    let p = edgesolver::mps::parse(&std::fs::read_to_string(file).unwrap())
        .unwrap()
        .lp;
    let point: HashMap<_, _> = std::io::stdin()
        .lock()
        .lines()
        .map(|s| {
            let s = s.unwrap();
            let (j, x) = s.split_once('\t').unwrap();
            (j.to_owned(), x.parse::<f64>().unwrap())
        })
        .collect();
    let x: Vec<_> = p
        .var_names
        .iter()
        .map(|j| *point.get(j).unwrap_or(&0.))
        .collect();
    let (_, z) = eval_primal(&p, &x);
    println!("{z}");
    for search in [old::polish, new::polish] {
        let (out, obj) = search(&p, &x, z, None).unwrap_or_else(|| (x.clone(), z));
        println!("{obj}");
        for (name, v) in p.var_names.iter().zip(out) {
            if v != 0. {
                println!("{name}\t{v}");
            }
        }
        println!();
    }
}
