use filigrane_appli::effacer_rapports;

#[test]
fn efface_les_rapports_de_plantage_seulement() {
    let d = tempfile::tempdir().unwrap();
    for nom in ["a.dmp", "b.DMP", "autre.txt"] {
        std::fs::write(d.path().join(nom), "x").unwrap();
    }
    std::fs::create_dir(d.path().join("dossier.dmp")).unwrap();
    effacer_rapports(d.path());
    let mut restes: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    restes.sort();
    assert_eq!(restes, ["autre.txt", "dossier.dmp"]);
    effacer_rapports(&d.path().join("absent"));
}
