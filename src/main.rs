// Import the program entry types - Purpose: Run the library and return its exit code
use feature_lineage_skew_ledger::command_line::{command_line_run, ConsoleSink};

// Define the main function - Purpose: Read the arguments, call command_line_run, and exit with its code
fn main() {
    // Create the argument list without the program name - Purpose: Pass only the command and flags
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    // Create the exit code from the run - Purpose: Tell the shell how it ended
    let code = command_line_run(&arguments, &mut ConsoleSink);
    // Exit with the code - Purpose: Report success, a failed gate, or an error
    std::process::exit(code);
}
