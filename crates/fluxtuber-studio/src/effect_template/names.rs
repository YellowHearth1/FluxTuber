//! Names made from what the streamer typed: an effect id and a costume name in Latin letters,
//! digits and dashes ("Злива помідорів" → "zlyva-pomidoriv").

/// Latin letters for an id made from a Ukrainian name ("Злива помідорів" → "zlyva-pomidoriv").
fn latin(c: char) -> &'static str {
    match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => "h",
        'ґ' => "g",
        'д' => "d",
        'е' => "e",
        'є' => "ie",
        'ж' => "zh",
        'з' => "z",
        'и' => "y",
        'і' => "i",
        'ї' => "i",
        'й' => "i",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ь' => "",
        'ю' => "iu",
        'я' => "ia",
        _ => "-",
    }
}

/// An effect id from a name: lower-case latin letters, digits and dashes, at most 48 long so
/// the server can still add a number.
pub fn id_from_name(name: &str) -> String {
    let mut id = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else {
            id.push_str(latin(c));
        }
    }
    let mut tidy = String::new();
    for part in id.split('-').filter(|p| !p.is_empty()) {
        if !tidy.is_empty() {
            tidy.push('-');
        }
        tidy.push_str(part);
    }
    let mut tidy: String = tidy.chars().take(48).collect();
    while tidy.ends_with('-') {
        tidy.pop();
    }
    if tidy.is_empty() {
        "effect".to_owned()
    } else {
        tidy
    }
}

/// The name avatar files give the costume, from what was typed: Latin letters, digits and
/// dashes, like `frog`. Empty when nothing usable was typed.
pub fn costume_name(typed: &str) -> String {
    // id_from_name gives a stand-in for names with no letters; a costume needs a real one.
    if !typed.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    let mut name: String = id_from_name(typed).chars().take(32).collect();
    while name.ends_with('-') {
        name.pop();
    }
    name
}
