
#[derive(Clone, Debug)]
pub struct Model {
    pub key: String,
    pub id: String,
    pub provider: String,
    pub group: String,
    pub name: String,
    pub variants: Vec<String>,
    pub hidden: bool,
    pub free: bool,
    pub latest: bool,
    pub inputs: Vec<String>,
    pub tools: bool,
    pub speed: Option<Speed>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Speed {
    pub base: String,
    pub id: String,
    pub faster: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttachmentInput {
    pub image: bool,
    pub pdf: bool,
}

pub const FREE_GROUP_KEY: &str = "free:opencode";

pub struct ModelGroup<'a> {
    pub category: String,
    pub items: Vec<&'a Model>,
}

pub struct FreeSplit<'a> {
    pub groups: Vec<ModelGroup<'a>>,
    pub free: Option<ModelGroup<'a>>,
}

pub fn split_free_models<'a>(groups: Vec<(String, Vec<&'a Model>)>) -> FreeSplit<'a> {
    let mut paid: Vec<ModelGroup<'a>> = Vec::with_capacity(groups.len());
    let mut free_items: Vec<&'a Model> = Vec::new();
    for (category, items) in groups {
        let mut kept: Vec<&'a Model> = Vec::new();
        for m in items {
            if m.free {
                free_items.push(m);
            } else {
                kept.push(m);
            }
        }
        if !kept.is_empty() {
            paid.push(ModelGroup { category, items: kept });
        }
    }
    let free = (!free_items.is_empty()).then(|| {
        let has_paid_opencode = paid.iter().any(|g| g.category == "opencode");
        ModelGroup {
            category: if has_paid_opencode { FREE_GROUP_KEY.to_owned() } else { "opencode".to_owned() },
            items: free_items,
        }
    });
    FreeSplit { groups: paid, free }
}