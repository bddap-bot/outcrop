use outcrop::{generate, Formation, Stage};

#[test]
fn same_seed_same_mesh() {
    let a = generate(&Formation::new(3), 0.3, Stage::Weathering).0;
    let b = generate(&Formation::new(3), 0.3, Stage::Weathering).0;
    assert!(a.triangles() > 1000);
    assert_eq!(a.indices, b.indices);
    assert!(a
        .vertices
        .iter()
        .zip(&b.vertices)
        .all(|(x, y)| x.pos == y.pos));
}

#[test]
fn seeds_differ() {
    let a = generate(&Formation::new(0), 0.3, Stage::Weathering).0;
    let b = generate(&Formation::new(3), 0.3, Stage::Weathering).0;
    assert_ne!(a.vertices.len(), b.vertices.len());
}
