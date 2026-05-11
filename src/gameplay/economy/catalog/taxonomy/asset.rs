use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct ResourceTaxonomyPolicyAsset {
    #[serde(default)]
    pub semantic_groups: Vec<ResourceTaxonomySemanticGroupAsset>,
    #[serde(default)]
    pub exclusive_semantic_groups: Vec<String>,
    #[serde(default)]
    pub required_group_combinations: Vec<ResourceTaxonomyRequirementAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResourceTaxonomySemanticGroupAsset {
    pub id: String,
    #[serde(default)]
    pub semantics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResourceTaxonomyRequirementAsset {
    pub when_group: String,
    #[serde(default)]
    pub require_any_of_groups: Vec<String>,
}
