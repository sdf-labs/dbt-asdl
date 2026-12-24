#![allow(missing_docs, dead_code)]

use bumpalo::Bump;
use dbt_asdl::Sexpr;

mod shared {
    include!(concat!(env!("OUT_DIR"), "/self_ref.rs"));
}

#[expect(
    unconditional_recursion,
    reason = "`ring` has a required self-reference, so a `ring` value has no end"
)]
pub mod arena {
    include!(concat!(env!("OUT_DIR"), "/self_ref_arena.rs"));
}

pub mod owned {
    include!(concat!(env!("OUT_DIR"), "/self_ref_owned.rs"));
}

#[expect(
    unconditional_recursion,
    reason = "`ring` has a required self-reference, so a `ring` value has no end"
)]
mod gen_sexpr {
    include!(concat!(env!("OUT_DIR"), "/self_ref_sexpr.rs"));
}

mod gen_views {
    include!(concat!(env!("OUT_DIR"), "/self_ref_views.rs"));
}

pub use gen_views::*;
pub use shared::*;

#[test]
fn self_referential_products_link_through_the_arena() {
    let bump = Bump::new();

    let chain: &arena::Chain<'_> = bump.alloc(arena::Chain {
        v: 1,
        next: Some(bump.alloc(arena::Chain { v: 2, next: None })),
    });
    let root: &arena::Scope<'_> = bump.alloc(arena::Scope {
        parent: None,
        depth: 0,
    });
    let scope: &arena::Scope<'_> = bump.alloc(
        arena::Scope {
            parent: None,
            depth: 1,
        }
        .with_parent(Some(root)),
    );
    let colored: &arena::Colored<'_> = bump.alloc(arena::Colored {
        c: Color::Red,
        next: Some(bump.alloc(arena::Colored {
            c: Color::Green,
            next: None,
        })),
    });
    let trailing: &arena::Trailing<'_> = bump.alloc(arena::Trailing {
        next: Some(bump.alloc(arena::Trailing {
            next: None,
            payload: Payload { x: 2 },
        })),
        payload: Payload { x: 1 },
    });
    let leading: &arena::Leading<'_> = bump.alloc(arena::Leading {
        payload: Payload { x: 1 },
        next: Some(bump.alloc(arena::Leading {
            payload: Payload { x: 2 },
            next: None,
        })),
    });

    assert_eq!(
        chain.to_owned(),
        owned::Chain {
            v: 1,
            next: Some(Box::new(owned::Chain { v: 2, next: None })),
        }
    );
    assert_eq!(
        scope.to_owned(),
        owned::Scope {
            parent: Some(Box::new(owned::Scope {
                parent: None,
                depth: 0,
            })),
            depth: 1,
        }
    );
    assert_eq!(
        colored.to_owned(),
        owned::Colored {
            c: Color::Red,
            next: Some(Box::new(owned::Colored {
                c: Color::Green,
                next: None,
            })),
        }
    );
    assert_eq!(
        trailing.to_owned(),
        owned::Trailing {
            next: Some(Box::new(owned::Trailing {
                next: None,
                payload: Payload { x: 2 },
            })),
            payload: Payload { x: 1 },
        }
    );
    assert_eq!(
        leading.to_owned(),
        owned::Leading {
            payload: Payload { x: 1 },
            next: Some(Box::new(owned::Leading {
                payload: Payload { x: 2 },
                next: None,
            })),
        }
    );

    assert_eq!(ChainRef::from(chain).next().map(|n| n.v()), Some(2));
    assert_eq!(ScopeRef::from(scope).parent().map(|p| p.depth()), Some(0));
    assert_eq!(ColoredRef::from(colored).next().map(|n| n.c()), Some(Color::Green));
    assert_eq!(TrailingRef::from(trailing).next().map(|n| n.payload()), Some(Payload { x: 2 }));
    assert_eq!(LeadingRef::from(leading).next().map(|n| n.payload()), Some(Payload { x: 2 }));

    assert_eq!(chain.to_sexpr(), "(Chain (v 1) (next (Chain (v 2))))");
    assert_eq!(scope.to_sexpr(), "(Scope (parent (Scope (depth 0))) (depth 1))");
    assert_eq!(colored.to_sexpr(), "(Colored (c Red) (next (Colored (c Green))))");
    assert_eq!(
        trailing.to_sexpr(),
        "(Trailing (next (Trailing (payload (Payload (x 2))))) (payload (Payload (x 1))))"
    );
    assert_eq!(
        leading.to_sexpr(),
        "(Leading (payload (Payload (x 1))) (next (Leading (payload (Payload (x 2))))))"
    );
    assert_eq!(chain.to_owned().to_sexpr(), chain.to_sexpr());
}
