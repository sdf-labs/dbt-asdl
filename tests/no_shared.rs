#![allow(missing_docs, dead_code)]

use bumpalo::Bump;
use dbt_asdl::Sexpr;

pub mod arena {
    include!(concat!(env!("OUT_DIR"), "/no_shared_arena.rs"));
}

pub mod owned {
    include!(concat!(env!("OUT_DIR"), "/no_shared_owned.rs"));
}

mod gen_sexpr {
    include!(concat!(env!("OUT_DIR"), "/no_shared_sexpr.rs"));
}

mod gen_views {
    include!(concat!(env!("OUT_DIR"), "/no_shared_views.rs"));
}

pub use gen_views::*;

#[test]
fn span_only_empty_product_ignores_span_in_equality_and_sexpr() {
    let bump = Bump::new();
    let a1: &arena::Marker<'_> = bump.alloc(arena::Marker {
        span_source: "a.sql:1",
    });
    let mut a2_val = arena::Marker {
        span_source: "b.sql:9",
    }
    .with_span_source("b.sql:10");
    a2_val.set_span_source("b.sql:11");
    let a2: &arena::Marker<'_> = bump.alloc(a2_val);

    assert_eq!(a1, a2);
    assert_eq!(a1.to_sexpr(), "(Marker)");
    assert_eq!(MarkerRef::from(a2).span_source(), "b.sql:11");

    let o1 = a1.to_owned();
    let o2 = a2.to_owned();
    assert_eq!(o1, o2);
    assert_eq!(o1.to_sexpr(), "(Marker)");
    assert_eq!(MarkerRef::from(&o2).span_source(), "b.sql:11");

    let ea1: &arena::Expr<'_> =
        bump.alloc(arena::Expr::Tagged(bump.alloc(arena::expr::Tagged { m: *a1 })));
    let ea2: &arena::Expr<'_> =
        bump.alloc(arena::Expr::Tagged(bump.alloc(arena::expr::Tagged { m: *a2 })));
    assert_eq!(ea1, ea2);
    assert_eq!(ea1.to_sexpr(), "(Tagged (m (Marker)))");

    let e1 = ea1.to_owned();
    let e2 = ea2.to_owned();
    assert_eq!(e1, e2);
    assert_eq!(e1.to_sexpr(), "(Tagged (m (Marker)))");
}
