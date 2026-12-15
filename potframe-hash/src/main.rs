use std::env;
use std::path::Path;
use std::process;

use potframe_hash::hash_folder;

fn main() {
    // env::args() yields the program name first, then the arguments.
    // `.nth(1)` takes the second item and returns an Option: Some(x) or None.
    let Some(folder) = env::args().nth(1) else {
        eprintln!("usage: potframe-hash <folder>");
        process::exit(2);
    };

    // `match` forces us to handle both outcomes of the Result.
    match hash_folder(Path::new(&folder)) {
        Ok(entries) => {
            // Printing happens only after everything succeeded, so a failure
            // never leaves half a JSON document on stdout.
            let json = serde_json::to_string_pretty(&entries)
                .expect("a list of plain strings and numbers always serializes");
            println!("{json}");
        }
        Err(message) => {
            eprintln!("error: {message}");
            process::exit(1);
        }
    }
}
