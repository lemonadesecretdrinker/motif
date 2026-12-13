use motif_model::security::Actor;
use motif_model::Model;
use std::sync::Arc;

pub fn registry() -> Arc<motif_meta::Registry> {
    let mut r = motif_archimate::registry();
    let _ = r.register(motif_core::package());
    Arc::new(r)
}

pub fn sample() -> (Model, Actor) {
    let a = Actor::person("t");
    let m = motif_framework::sample::maritime(registry(), &a).unwrap();
    (m, a)
}
