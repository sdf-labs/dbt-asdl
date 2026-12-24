#![allow(missing_docs, dead_code)]

use bumpalo::Bump;
use bumpalo::collections::Vec as BVec;
use dbt_asdl::Sexpr;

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

fn holder<'a>(bump: &'a Bump, xs: &[i32]) -> arena::Holder<'a> {
    arena::Holder {
        xs: BVec::from_iter_in(xs.iter().copied(), bump),
    }
}

fn owned_holder(xs: &[i32]) -> owned::Holder {
    owned::Holder { xs: xs.to_vec() }
}

#[test]
fn products_embed_sequence_product_by_value() {
    let bump = Bump::new();

    let outer: &arena::Outer<'_> = bump.alloc(arena::Outer {
        inner: arena::ByValue {
            held: holder(&bump, &[1, 2]),
        },
    });
    let by_option: &arena::ByOption<'_> = bump.alloc(arena::ByOption {
        held: Some(holder(&bump, &[3])),
    });
    let by_attribute: &arena::ByAttribute<'_> = bump.alloc(
        arena::ByAttribute {
            held: holder(&bump, &[]),
            x: 4,
        }
        .with_held(holder(&bump, &[5])),
    );

    assert_eq!(
        outer.to_owned(),
        owned::Outer {
            inner: owned::ByValue {
                held: owned_holder(&[1, 2]),
            },
        }
    );
    assert_eq!(
        by_option.to_owned(),
        owned::ByOption {
            held: Some(owned_holder(&[3])),
        }
    );
    assert_eq!(
        by_attribute.to_owned(),
        owned::ByAttribute {
            held: owned_holder(&[5]),
            x: 4,
        }
    );

    assert_eq!(OuterRef::from(outer).inner().held().xs(), &[1, 2]);
    assert_eq!(ByOptionRef::from(by_option).held().map(|h| h.xs()), Some(&[3][..]));
    assert_eq!(ByAttributeRef::from(by_attribute).held().xs(), &[5]);

    assert_eq!(outer.to_sexpr(), "(Outer (inner (ByValue (held (Holder (xs [1 2]))))))");
    assert_eq!(by_option.to_sexpr(), "(ByOption (held (Holder (xs [3]))))");
    assert_eq!(by_attribute.to_sexpr(), "(ByAttribute (held (Holder (xs [5]))) (x 4))");
    assert_eq!(outer.to_owned().to_sexpr(), outer.to_sexpr());
}
