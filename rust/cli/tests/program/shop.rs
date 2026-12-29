use super::program::write;
use std::path::Path;

const FILES: [(&str, &str); 5] = [
    (
        "profile.json",
        r#"{"name":"Shop","prelude":"shop.loom","preludeDocs":"shop.md","docs":{"shopguide":"guide.md"},"libraries":["shop.json"]}"#,
    ),
    (
        "shop.loom",
        "component PriceBadge(item) { Text(shop.price(item)) }\n",
    ),
    (
        "shop.md",
        "# Shop prelude\n\nUse `PriceBadge(item)` for prices.\n",
    ),
    (
        "guide.md",
        "# Shop guide\n\n## Checkout\n\nAlways show the currency.\n",
    ),
    (
        "shop.json",
        r#"{"name":"shop","summary":"Sample shop helpers.","functions":[
{"name":"shop.price","parameters":["item","currency"],"parameterDetails":[{"name":"item","type":"string","nullable":false},{"name":"currency","type":"string","nullable":true}],"optional":1,"kind":"pure","access":"public","summary":"Formats a price.","returnType":"string","examples":["shop.price(\"tea\")"]},
{"name":"shop.buy","parameters":["item"],"optional":0,"kind":"action","access":"user","permission":"shop.buy","summary":"Buys an item."},
{"name":"shop.stock","parameters":[],"optional":0,"kind":"source","access":"app","summary":"Current stock."},
{"name":"shop.search","parameters":["query"],"optional":0,"kind":"async","access":"public","summary":"Searches catalog."}]}"#,
    ),
];

pub fn profile(folder: &Path) {
    for (name, text) in FILES {
        write(folder, &format!("host/{name}"), text);
    }
}
