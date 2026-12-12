use gpui_form::{FormSchema, ValidationSink};

#[derive(Clone, Debug, PartialEq, FormSchema)]
struct Owner {
    value: String,
}

#[derive(Clone, Debug, PartialEq, FormSchema)]
struct Other {
    value: String,
}

fn validate(out: &mut ValidationSink<'_, Owner>) {
    out.at(Other::VALUE)
        .error("wrong-model", "wrong model".into());
}

fn main() {}
