#![allow(missing_docs, dead_code)]

use dbt_asdl::{Arena, ArenaList, Sexpr, arena_list};

pub mod arena {
    include!(concat!(env!("OUT_DIR"), "/embedded_seq_arena.rs"));
}

pub mod owned {
    include!(concat!(env!("OUT_DIR"), "/embedded_seq_owned.rs"));
}

mod gen_sexpr {
    include!(concat!(env!("OUT_DIR"), "/embedded_seq_sexpr.rs"));
}

mod gen_views {
    include!(concat!(env!("OUT_DIR"), "/embedded_seq_views.rs"));
}

pub use gen_views::*;

fn holder<'a>(arena: &'a Arena, xs: &[i32]) -> arena::Holder<'a> {
    arena::Holder::new(ArenaList::from_slice_in(xs, arena))
}

fn owned_holder(xs: &[i32]) -> owned::Holder {
    owned::Holder { xs: xs.to_vec() }
}

#[test]
fn products_embed_sequence_product_by_value() {
    let arena = Arena::new();

    let outer: arena::OuterRef<'_> =
        arena::Outer::new(arena::ByValue::new(holder(&arena, &[1, 2]))).alloc(&arena);
    let by_option: arena::ByOptionRef<'_> =
        arena::ByOption::new(Some(holder(&arena, &[3]).alloc(&arena))).alloc(&arena);
    let by_attribute: arena::ByAttributeRef<'_> = arena::ByAttribute::new(holder(&arena, &[]), 4)
        .with_held(holder(&arena, &[5]))
        .alloc(&arena);
    let default_outer: arena::OuterRef<'_> = arena::Outer::default().alloc(&arena);
    assert!(OuterRef::from(default_outer).inner().held().xs().is_empty());

    let owned_outer = outer.to_owned();
    let owned_by_option = by_option.to_owned();
    let owned_by_attribute = by_attribute.to_owned();

    assert_eq!(
        owned_outer,
        owned::Outer {
            inner: owned::ByValue {
                held: owned_holder(&[1, 2]),
            },
        }
    );
    assert_eq!(
        owned_by_option,
        owned::ByOption {
            held: Some(owned_holder(&[3])),
        }
    );
    assert_eq!(
        owned_by_attribute,
        owned::ByAttribute {
            held: owned_holder(&[5]),
            x: 4,
        }
    );

    assert_eq!(owned_outer.to_arena(&arena), *outer);
    assert_eq!(owned_by_option.to_arena(&arena), *by_option);
    assert_eq!(owned_by_attribute.to_arena(&arena), *by_attribute);

    let from_macro = arena::Holder::new(arena_list![in &arena; 10, 20, 30, 40]);
    assert_eq!(from_macro.xs, [10, 20, 30, 40]);

    assert_eq!(OuterRef::from(outer).inner().held().xs(), &[1, 2]);
    assert_eq!(ByOptionRef::from(by_option).held().map(|h| h.xs()), Some(&[3][..]));
    assert_eq!(ByAttributeRef::from(by_attribute).held().xs(), &[5]);

    assert_eq!(outer.to_sexpr(), "(Outer (inner (ByValue (held (Holder (xs [1 2]))))))");
    assert_eq!(by_option.to_sexpr(), "(ByOption (held (Holder (xs [3]))))");
    assert_eq!(by_attribute.to_sexpr(), "(ByAttribute (held (Holder (xs [5]))) (x 4))");
    assert_eq!(owned_outer.to_sexpr(), outer.to_sexpr());
}
