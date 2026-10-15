#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Crop {
    Corn,
    Popcorn,
    Wheat,
    Rice,
    Sorghum,
    WhiteOat,
    BlackOat,
    Barley,
    Rye,
    Triticale,
    PearlMillet,
    Buckwheat,
    CanarySeed,
    Quinoa,
    Soybean,
    Sunflower,
    Canola,
    Peanut,
    Sesame,
    Flaxseed,
    Cottonseed,
    CastorBean,
    Crambe,
    Chia,
    Bean,
    Cowpea,
    MungBean,
    Pea,
    Lentil,
    Chickpea,
    Coffee,
    Cocoa,
    Brachiaria,
    Panicum,
    ForageRadish,
    Crotalaria,
    Ryegrass,
    Vetch,
    Lupin,
    PigeonPea,
    JackBean,
    VelvetBean,
}

text_enum!(Crop, "crop", "Cultura inválida.", {
    Corn => "corn",
    Popcorn => "popcorn",
    Wheat => "wheat",
    Rice => "rice",
    Sorghum => "sorghum",
    WhiteOat => "white_oat",
    BlackOat => "black_oat",
    Barley => "barley",
    Rye => "rye",
    Triticale => "triticale",
    PearlMillet => "pearl_millet",
    Buckwheat => "buckwheat",
    CanarySeed => "canary_seed",
    Quinoa => "quinoa",
    Soybean => "soybean",
    Sunflower => "sunflower",
    Canola => "canola",
    Peanut => "peanut",
    Sesame => "sesame",
    Flaxseed => "flaxseed",
    Cottonseed => "cottonseed",
    CastorBean => "castor_bean",
    Crambe => "crambe",
    Chia => "chia",
    Bean => "bean",
    Cowpea => "cowpea",
    MungBean => "mung_bean",
    Pea => "pea",
    Lentil => "lentil",
    Chickpea => "chickpea",
    Coffee => "coffee",
    Cocoa => "cocoa",
    Brachiaria => "brachiaria",
    Panicum => "panicum",
    ForageRadish => "forage_radish",
    Crotalaria => "crotalaria",
    Ryegrass => "ryegrass",
    Vetch => "vetch",
    Lupin => "lupin",
    PigeonPea => "pigeon_pea",
    JackBean => "jack_bean",
    VelvetBean => "velvet_bean",
});

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;

    #[test]
    fn every_crop_of_the_doc_round_trips_through_its_stored_value() {
        assert_eq!(Crop::ALL.len(), 42);
        for crop in Crop::ALL {
            assert_eq!(crop.as_str().parse::<Crop>().unwrap(), *crop);
        }
    }

    #[test]
    fn rejects_an_unknown_crop_on_the_crop_field() {
        assert!(matches!(
            "soja".parse::<Crop>(),
            Err(DomainError::Invalid { field: "crop", .. })
        ));
    }
}
