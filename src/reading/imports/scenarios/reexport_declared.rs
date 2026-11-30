//! The names a TypeScript file exports, as a glob of it sees them.

use super::reexport::{site, sites};

#[test]
fn ts_a_glob_finds_ambient_and_destructured_exports() {
    for declaration in [
        "export declare const d: number;",
        "export declare function d(): void;",
        "export declare class d {}",
        "export declare namespace d {}",
        "export declare enum d { A }",
        "export declare type d = 1;",
        "export const { d } = o;",
        "export const { x: d } = o;",
        "export const [d] = o;",
        "export const { a: [d] } = o;",
    ] {
        let files = [
            ("a.ts", declaration),
            ("b.ts", "export * from './a';\n"),
            ("m.ts", "import { d } from './b';\n"),
        ];
        assert_eq!(
            sites(&files, "m.ts"),
            [site(1, "a.ts", "d")],
            "{declaration}"
        );
    }
}

#[test]
fn ts_a_default_export_is_not_a_named_export_of_its_own_name() {
    // why: `export default function d` exports `default`, so `d` can only come from the other glob.
    let files = [
        ("a.ts", "export default function d() {}\n"),
        ("z.ts", "export const d = 1;\n"),
        ("b.ts", "export * from './a';\nexport * from './z';\n"),
        ("m.ts", "import { d } from './b';\n"),
    ];
    assert_eq!(sites(&files, "m.ts"), [site(1, "z.ts", "d")]);
}
