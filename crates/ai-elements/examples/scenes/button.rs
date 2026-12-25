use super::*;
use ai_elements::*;

pub fn scenes() -> Vec<Scene> {
    vec![Scene { name: "button", size: (640., 120.), act: None, build: |_, cx| still(cx, |_, _| {
        let row = |size: ButtonSize| div().flex().items_center().gap(u(8.)).children([Variant::Default, Variant::Destructive, Variant::Outline, Variant::Secondary, Variant::Ghost].map(|v| {
            Button::new(ElementId::Name(format!("{v:?}{size:?}").into())).variant(v).size(size).child("Button")
        }));
        div().flex().flex_col().gap(u(8.)).p(u(16.)).child(row(ButtonSize::Default))
            .child(row(ButtonSize::Sm).child(Button::new("icon").variant(Variant::Outline).size(ButtonSize::Icon).round().child(Icon::new("arrow-down")))
                .child(Button::new("off").disabled(true).size(ButtonSize::IconSm).child(Icon::new("corner-down-left"))).child(Spinner::new()))
    }) }]
}
