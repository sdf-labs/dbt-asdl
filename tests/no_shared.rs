#![allow(missing_docs, dead_code)]

use dbt_asdl::{Arena, ArenaStr, Sexpr};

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
    let arena = Arena::new();
    let a1: arena::MarkerRef<'_> = arena::Marker::new(ArenaStr::from_str("a.sql:1")).alloc(&arena);
    let mut a2_val = arena::Marker::new(ArenaStr::from_str("b.sql:9"))
        .with_span_source(ArenaStr::from_str("b.sql:10"));
    a2_val.set_span_source(ArenaStr::from_str("b.sql:11"));
    let a2: arena::MarkerRef<'_> = a2_val.alloc(&arena);

    assert_eq!(a1, a2);
    assert_eq!(a1.to_sexpr(), "(Marker)");
    assert_eq!(MarkerRef::from(a2).span_source(), "b.sql:11");

    let o1 = a1.to_owned();
    let o2 = a2.to_owned();
    assert_eq!(o1, o2);
    assert_eq!(o1.to_sexpr(), "(Marker)");
    assert_eq!(MarkerRef::from(&o2).span_source(), "b.sql:11");
    assert_eq!(o1.to_arena(&arena), *a1);

    let ea1: arena::ExprRef<'_> = arena::Expr::tagged(&arena, *a1);
    let ea2: arena::ExprRef<'_> = arena::expr::Tagged { m: *a2 }.alloc(&arena);
    let empty: arena::ExprRef<'_> = arena::Expr::empty(&arena);
    assert_eq!(ea1, ea2);
    assert_eq!(ea1.to_sexpr(), "(Tagged (m (Marker)))");
    assert_eq!(empty.to_sexpr(), "Empty");

    let e1 = ea1.to_owned();
    let e2 = ea2.to_owned();
    assert_eq!(e1, e2);
    assert_eq!(e1.to_sexpr(), "(Tagged (m (Marker)))");
    assert_eq!(e1.to_arena(&arena), ea1);
    assert_eq!(empty.to_owned().to_arena(&arena), empty);
}
