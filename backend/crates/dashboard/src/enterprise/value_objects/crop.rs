/// The crops of `inventory`, by their stored names; `app` tests that the two lists are the same.
pub const CROPS: &[&str] = &[
    "corn",
    "popcorn",
    "wheat",
    "rice",
    "sorghum",
    "white_oat",
    "black_oat",
    "barley",
    "rye",
    "triticale",
    "pearl_millet",
    "buckwheat",
    "canary_seed",
    "quinoa",
    "soybean",
    "sunflower",
    "canola",
    "peanut",
    "sesame",
    "flaxseed",
    "cottonseed",
    "castor_bean",
    "crambe",
    "chia",
    "bean",
    "cowpea",
    "mung_bean",
    "pea",
    "lentil",
    "chickpea",
    "coffee",
    "cocoa",
    "brachiaria",
    "panicum",
    "forage_radish",
    "crotalaria",
    "ryegrass",
    "vetch",
    "lupin",
    "pigeon_pea",
    "jack_bean",
    "velvet_bean",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crop(&'static str);

impl Crop {
    pub fn parse(text: &str) -> Option<Self> {
        CROPS.iter().find(|crop| **crop == text).copied().map(Self)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }
}
