
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropType {
    Number,
    Integer,
    String,
    Bool,
    Color,
    Size,
    MemoVersion,
    Enum(&'static str),
    Handler,
    Function,
    Node,
    Nodes,
    Handle(&'static str),
    Record(&'static str),
    List(&'static str),
    Map,
    Any,
}

#[derive(Clone, Copy, Debug)]
pub struct PropSpec {
    name: &'static str,
    ty: PropType,
    required: bool,
}

impl PropSpec {
    pub const fn new(name: &'static str, ty: PropType, required: bool) -> Self {
        PropSpec { name, ty, required }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn ty(&self) -> PropType {
        self.ty
    }

    pub fn required(&self) -> bool {
        self.required
    }
}

#[derive(Debug)]
pub struct PropsSpec {
    name: &'static str,
    base: Option<&'static PropsSpec>,
    own: &'static [PropSpec],
}

impl PropsSpec {
    pub const fn new(name: &'static str, base: Option<&'static PropsSpec>, own: &'static [PropSpec]) -> Self {
        PropsSpec { name, base, own }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn get(&self, key: &str) -> Option<&'static PropSpec> {
        self.own.iter().find(|p| p.name == key).or_else(|| self.base.and_then(|b| b.get(key)))
    }

    pub fn all(&self) -> impl Iterator<Item = &'static PropSpec> {
        self.base.into_iter().flat_map(|b| b.all().collect::<Vec<_>>()).chain(self.own.iter())
    }
}