use std::env;
use std::path::Path;
use std::process;

use potframe_render::render_frame;

// Gives us `async fn main`. current_thread = one thread is plenty for one child process.
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    // Slice pattern: matches only if there are exactly three arguments, and
    // names them. Like `blend, frame, out = args` in Python, but a mismatch
    // takes the `else` branch instead of raising ValueError.
    let [blend, frame, out_dir] = args.as_slice() else {
        usage();
    };
    let Ok(frame) = frame.parse::<u32>() else {
        usage();
    };
    if !Path::new(blend).is_file() {
        fail(&format!("{blend} not found"));
    }

    let blender = env::var("BLENDER").unwrap_or_else(|_| "blender".to_string());
    match render_frame(
        &blender,
        Path::new(blend),
        frame,
        Path::new(out_dir),
        |line| eprintln!("{line}"),
    )
    .await
    {
        Ok(png) => println!("{}", png.display()),
        Err(message) => fail(&message),
    }
}

/// `-> !` means "never returns" (the process exits), so it fits anywhere.
fn usage() -> ! {
    eprintln!("usage: potframe-render <file.blend> <frame> <output-folder>");
    process::exit(2);
}

fn fail(message: &str) -> ! {
    eprintln!("error: {message}");
    process::exit(1);
}
