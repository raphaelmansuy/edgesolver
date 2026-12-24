# Can you trust the solver? Checking answers with Lean 4

[Documentation index](../README.md) · [The proofs](../../formal/kortralcert/) · [The plan](../../specs/57-lean4-formal-verification-plan.md)

*A solver makes two claims. One is easy to check and one is hard. This article explains the hard one, what Kortral does about it today, and what is still missing.*

## Two claims, one easy and one hard

When Kortral says “20 tables and 60 chairs, proven best”, it claims two things.

**“This plan keeps your rules.”** You can check that in a minute. Add up the hours, add up the planks, compare with the limits.

**“No other plan is better.”** You cannot check that by looking at the plan. You would have to rule out every other plan, and there may be billions. If the solver has a mistake here, nothing looks wrong. You get a legal plan, a confident message, and you never learn that a better one existed.

So mistakes of the second kind are quiet. They come from small things: a sign the wrong way round, a rounding error in the last digit, two threads that update the same number at the same moment. We met several while building Kortral.

## Search with any trick, check with none

There is a well-known way out. Do not try to prove that a big, clever program has no mistakes. Let it search however it likes, but make it write down why its answer is right. Then check that record with a small, simple program.

![Kortral searches fast, writes a record, and a small checker says yes or no](../images/proof-check.png)

Finding the way out of a maze is hard. Checking a route that somebody hands you is easy. The checker can be so short that people can read all of it.

For the joiner from our [first example](../../README.md#how-it-works), the record is tiny. Take the work rule 10 times and the wood rule 20 times, and add them up:

```text
10 × (2 tables + chairs ≤ 100)   gives   20 tables + 10 chairs ≤ 1,000
20 × (  tables + chairs ≤  80)   gives   20 tables + 20 chairs ≤ 1,600
                                 sum     40 tables + 30 chairs ≤ 2,600
```

The left side of the last line is exactly her profit. So no plan can earn more than $2,600, and we did not look at a single other plan. The numbers 10 and 20 are the whole proof. They are also the *shadow prices*: one more hour is worth $10, and one more plank $20.

Problems with whole numbers need a longer record, because the solver splits the problem into many cases. The idea is the same.

## What Lean 4 adds

[Lean 4](https://lean-lang.org) is a programming language for mathematical proofs. You write a statement and its proof, and a small core program checks every step. If a step is missing, it refuses.

Kortral uses Lean for the mathematics behind the solver. Many of its shortcuts rest on a small theorem, such as “if this switch is off, that amount must be zero, so this limit can be made tighter”. If the theorem has a gap, the shortcut may throw away the best plan. Each theorem in [`formal/kortralcert/`](../../formal/kortralcert/) is proven once, and a computer checks it again whenever the proofs change.

## What is checked today, and what is not

| | Today |
|---|---|
| **The mathematics of important shortcuts** | Proven in Lean 4: 33 main theorems about bounds, simplifications, cuts and shared bounds. No step is left open. |
| **The Rust code** | Not proven. The theorems describe the idea. They cannot tell whether the code follows it exactly. Tests cover that part. |
| **One answer: does the plan keep the rules?** | Kortral recalculates every rule and reports the largest miss as `violation`. |
| **One answer: is it really the best?** | `--proof` writes a proof file in the public VIPR format, which a separate program can check. It works for smaller models where the search finishes. Kortral says so when it cannot complete the file. |
| **The Lean text from `--lean4-cert`** | It checks very little: only that the bound and the score are in the right order. It is **not** a proof that the plan is the best. |

The last row is easy to misread, so to be clear: if you need evidence that an outsider can check, use the VIPR file.

## Get a proof you can check

```bash
kortral joiner.lp --proof joiner.vipr
```

Check the file with [`viprchk`](https://github.com/scipopt/vipr), which was written by other people for exactly this purpose. The script [`check_vipr.py`](../../scripts/check_vipr.py) also compares the proof with your original model.

To check the theorems yourself, install Lean 4 and run:

```bash
cd formal/kortralcert
lake build
```

## Why this matters for AI assistants

When an assistant writes a model, there are three places where things can go wrong:

1. The assistant misreads your request.
2. The solver makes a mistake.
3. The plan is right, but breaks a rule that nobody wrote down.

Proofs help only with the second. For the third, keep the rules that must never be broken, such as rest times or safety limits, in a separate check that no assistant can edit. Run every plan through it before anyone acts. That check can be ten lines of ordinary code. For the first, there is no substitute for reading the model. See [five rules for answers you can trust](../ai-agents.md#4-five-rules-for-answers-you-can-trust).

## What we would like to do next

These are plans, not features:

- A checker in Lean for complete proofs of whole-number problems.
- Lean text that proves a single answer, not just the order of two numbers.
- A way to call Kortral from inside Lean, to find proofs that Lean then checks.

The [technical plan](../../specs/57-lean4-formal-verification-plan.md) has the details. If you know Lean, [we would be glad of your help](../../CONTRIBUTING.md).
