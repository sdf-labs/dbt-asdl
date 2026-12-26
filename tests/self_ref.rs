#![allow(missing_docs, dead_code)]

use dbt_asdl::{Arena, Sexpr};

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

#[expect(
    unconditional_recursion,
    reason = "`ring` has a required self-reference, so a `ring` value has no end"
)]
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
    let arena = Arena::new();

    let chain: arena::ChainRef<'_> =
        arena::Chain::new(&arena, 1, Some(arena::Chain::new(&arena, 2, None)));
    let root: arena::ScopeRef<'_> = arena::Scope::new(&arena, None, 0);
    let scope_mut = arena::Scope::new(&arena, None, 1);
    scope_mut.set_parent(Some(root));
    let scope: arena::ScopeRef<'_> = scope_mut;
    let colored: arena::ColoredRef<'_> = arena::Colored::new(
        &arena,
        Color::Red,
        Some(arena::Colored::new(&arena, Color::Green, None)),
    );
    let trailing: arena::TrailingRef<'_> = arena::Trailing::new(
        &arena,
        Some(arena::Trailing::new(&arena, None, Payload::new(2))),
        Payload::new(1),
    );
    let leading: arena::LeadingRef<'_> = arena::Leading::new(
        &arena,
        Payload::new(1),
        Some(arena::Leading::new(&arena, Payload::new(2), None)),
    );

    let owned_chain = chain.to_owned();
    let owned_scope = scope.to_owned();
    let owned_colored = colored.to_owned();
    let owned_trailing = trailing.to_owned();
    let owned_leading = leading.to_owned();

    assert_eq!(
        owned_chain,
        owned::Chain {
            v: 1,
            next: Some(Box::new(owned::Chain { v: 2, next: None })),
        }
    );
    assert_eq!(
        owned_scope,
        owned::Scope {
            parent: Some(Box::new(owned::Scope {
                parent: None,
                depth: 0,
            })),
            depth: 1,
        }
    );
    assert_eq!(
        owned_colored,
        owned::Colored {
            c: Color::Red,
            next: Some(Box::new(owned::Colored {
                c: Color::Green,
                next: None,
            })),
        }
    );
    assert_eq!(
        owned_trailing,
        owned::Trailing {
            next: Some(Box::new(owned::Trailing {
                next: None,
                payload: Payload { x: 2 },
            })),
            payload: Payload { x: 1 },
        }
    );
    assert_eq!(
        owned_leading,
        owned::Leading {
            payload: Payload { x: 1 },
            next: Some(Box::new(owned::Leading {
                payload: Payload { x: 2 },
                next: None,
            })),
        }
    );

    assert_eq!(owned_chain.to_arena(&arena), chain);
    assert_eq!(owned_scope.to_arena(&arena), scope);
    assert_eq!(owned_colored.to_arena(&arena), colored);
    assert_eq!(owned_trailing.to_arena(&arena), trailing);
    assert_eq!(owned_leading.to_arena(&arena), leading);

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
    assert_eq!(owned_chain.to_sexpr(), chain.to_sexpr());
}
