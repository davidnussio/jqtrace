use clap::{Parser, ValueEnum};
use jqtrace::{Options, Plan, Trace};
use std::{
    fs::File,
    io::{self, BufReader, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
}

/// Inspect the stages of a jq filter on one JSON document using jaq.
#[derive(Parser)]
#[command(version, after_help = "Example: echo '[1,2]' | jqtrace '.[] | . + 1'")]
struct Args {
    /// Top-level pipeline. Quote it to protect it from the shell.
    filter: String,
    /// Input file (default: stdin).
    file: Option<PathBuf>,
    /// Text keeps results on stdout and stage counts on stderr.
    #[arg(long, value_enum, default_value = "text")]
    format: Format,
    /// Show up to N values per stage (JSON report defaults to 20).
    #[arg(long)]
    samples: Option<usize>,
    /// Total sample payload budget in bytes.
    #[arg(long,default_value_t=Options::default().sample_bytes)]
    sample_bytes: usize,
    /// Maximum emissions across all stages.
    #[arg(long,default_value_t=Options::default().max_events)]
    max_events: usize,
    /// Maximum combined output payload in bytes.
    #[arg(long,default_value_t=Options::default().output_bytes)]
    output_bytes: usize,
    /// Inspect one recorded stage (one-based, text mode).
    #[arg(long, conflicts_with = "lineage")]
    step: Option<std::num::NonZeroUsize>,
    /// Trace one final result through the pipeline (one-based, text mode).
    #[arg(long)]
    lineage: Option<std::num::NonZeroUsize>,
    /// Explain empty streams and suggest evidence-based edits.
    #[arg(long)]
    explain: bool,
    /// Enter supported nested filters during the same execution.
    #[arg(long)]
    nested: bool,
}

fn execute(args: &Args) -> Result<Trace, String> {
    if (args.explain || args.step.is_some() || args.lineage.is_some())
        && matches!(args.format, Format::Json)
    {
        return Err("--explain, --step and --lineage require text format".into());
    }
    let compile = if args.nested {
        Plan::compile_nested
    } else {
        Plan::compile
    };
    let plan = compile(&args.filter).map_err(|e| e.to_string())?;
    let input = match args.file.as_deref() {
        Some(path) if path != std::path::Path::new("-") => {
            let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
            serde_json::from_reader(BufReader::new(file))
                .map_err(|e| format!("{}: {e}", path.display()))?
        }
        _ => serde_json::from_reader(io::stdin().lock()).map_err(|e| format!("stdin: {e}"))?,
    };
    let samples = args.samples.unwrap_or(match args.format {
        Format::Json => Options::default().samples,
        Format::Text => 0,
    });
    plan.run(
        input,
        Options {
            samples,
            sample_bytes: args.sample_bytes,
            max_events: args.max_events,
            output_bytes: args.output_bytes,
        },
    )
    .map_err(|e| e.to_string())
}

fn render_children(
    log: &mut impl Write,
    trace: &Trace,
    stage: usize,
    prefix: &str,
    explain: bool,
) -> io::Result<()> {
    for child in trace.nested.iter().filter(|n| n.stage == stage) {
        for sub in &child.trace.stages {
            let id = format!("{prefix}.{}", sub.id + 1);
            writeln!(
                log,
                "    {id}  {} → {}  {}",
                sub.inputs, sub.outputs, sub.expression
            )?;
            if explain {
                for d in child.trace.diagnostics.iter().filter(|d| d.stage == sub.id) {
                    writeln!(log, "        {}  {}", d.code, d.message)?;
                }
            }
            render_children(log, &child.trace, sub.id, &id, explain)?;
        }
    }
    Ok(())
}

fn render(args: &Args, trace: &Trace) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    match args.format {
        Format::Json => {
            serde_json::to_writer(&mut out, trace)?;
            writeln!(out)?;
        }
        Format::Text => {
            let stages = match args.step {
                Some(n) => {
                    let stage = trace.stages.get(n.get() - 1).ok_or_else(|| {
                        io::Error::other(format!(
                            "stage {n} unavailable ({} stages)",
                            trace.stages.len()
                        ))
                    })?;
                    std::slice::from_ref(stage)
                }
                None => trace.stages.as_slice(),
            };
            let path = args
                .lineage
                .map(|n| {
                    trace.lineage(n.get() - 1).ok_or_else(|| {
                        io::Error::other(format!(
                            "result {n} unavailable ({} results)",
                            trace.output.len()
                        ))
                    })
                })
                .transpose()?;
            let mut log = io::stderr().lock();
            for stage in stages {
                writeln!(
                    log,
                    "{:02}  {} → {}  {}",
                    stage.id + 1,
                    stage.inputs,
                    stage.outputs,
                    stage.expression
                )?;
                render_children(
                    &mut log,
                    trace,
                    stage.id,
                    &(stage.id + 1).to_string(),
                    args.explain,
                )?;
                if let Some(path) = &path {
                    let hop = &path[stage.id];
                    write!(
                        log,
                        "    input #{} → output #{}",
                        hop.input + 1,
                        hop.output + 1
                    )?;
                    if args.samples.unwrap_or_default() > 0 {
                        match hop.value {
                            Some(value) => write!(log, "  {value}")?,
                            None => write!(log, "  (not sampled)")?,
                        }
                    }
                    writeln!(log)?;
                } else if args.samples.unwrap_or(0) > 0 {
                    for index in stage.links.iter().filter_map(|link| link.sample) {
                        writeln!(log, "    {}", trace.events[index].value)?;
                    }
                    if stage.omitted > 0 {
                        writeln!(log, "    … {} omitted", stage.omitted)?;
                    }
                }
                if args.explain {
                    for d in trace.diagnostics.iter().filter(|d| d.stage == stage.id) {
                        writeln!(log, "    {}  {}", d.code, d.message)?;
                        if let Some(edit) = &d.suggestion {
                            let mut fixed = args.filter.clone();
                            fixed.replace_range(edit.start..edit.end, &edit.replacement);
                            writeln!(log, "    Try: {fixed}")?;
                        }
                    }
                }
            }
            for value in &trace.output {
                writeln!(out, "{value}")?;
            }
        }
    }
    out.flush()
}

fn main() -> ExitCode {
    let args = Args::parse();
    let result = execute(&args).and_then(|trace| match render(&args, &trace) {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        r => r.map_err(|e| format!("writing trace: {e}")),
    });
    if let Err(error) = result {
        eprintln!("jqtrace: {error}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
