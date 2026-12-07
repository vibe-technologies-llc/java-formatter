package javaformatter.maven;

import org.apache.maven.plugin.AbstractMojo;
import org.apache.maven.plugin.MojoExecutionException;
import org.apache.maven.plugin.MojoFailureException;
import org.apache.maven.plugins.annotations.Parameter;
import org.apache.maven.project.MavenProject;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.stream.Stream;

public abstract class JavaFormatterMojo extends AbstractMojo {
    static final int EXIT_SUCCESS = 0;
    static final int EXIT_WOULD_CHANGE = 1;

    @Parameter(defaultValue = "${project}", readonly = true, required = true)
    private MavenProject project;

    @Parameter(property = "java-formatter.executable", defaultValue = ExecutableLocator.DEFAULT_NAME)
    private String executable;

    @Parameter
    private List<File> sources;

    @Parameter
    private List<File> additionalSources;

    @Parameter(property = "java-formatter.preset")
    private String preset;

    @Parameter
    private Map<String, String> settings;

    @Parameter(property = "java-formatter.configFile")
    private File configFile;

    @Parameter(property = "java-formatter.jobs")
    private Integer jobs;

    @Parameter(property = "java-formatter.changedOnly", defaultValue = "false")
    private boolean changedOnly;

    @Parameter(property = "java-formatter.since")
    private String since;

    @Parameter(property = "java-formatter.skip", defaultValue = "false")
    private boolean skip;

    protected Optional<String> skipReason() {
        return Optional.empty();
    }

    protected abstract List<String> modeArguments();

    protected abstract void handle(int exitCode, String output) throws MojoExecutionException, MojoFailureException;

    @Override
    public final void execute() throws MojoExecutionException, MojoFailureException {
        Optional<String> skipReason = skip ? Optional.of("java-formatter.skip is set") : skipReason();

        if (skipReason.isPresent()) {
            getLog().info("Skipping java-formatter: " + skipReason.get());
            return;
        }

        File baseDirectory = project.getBasedir();
        List<String> paths = existingPaths(baseDirectory);

        if (paths.isEmpty()) {
            getLog().info("No files to format");
            return;
        }

        File binary = ExecutableLocator.locate(executable, baseDirectory);
        Result result = run(binary, arguments(paths), baseDirectory);

        handle(result.exitCode(), result.output());
    }

    private static Result run(File binary, List<String> arguments, File baseDirectory) throws MojoExecutionException {
        List<String> command = new ArrayList<>();

        command.add(binary.getAbsolutePath());
        command.addAll(arguments);

        ProcessBuilder builder = new ProcessBuilder(command).directory(baseDirectory).redirectErrorStream(true);

        try {
            Process process = builder.start();

            process.getOutputStream().close();
            try (InputStream output = process.getInputStream()) {
                String text = new String(output.readAllBytes(), StandardCharsets.UTF_8);

                return new Result(process.waitFor(), text);
            }
        } catch (IOException error) {
            throw new FormatterStartException(binary, error);
        } catch (InterruptedException error) {
            Thread.currentThread().interrupt();
            throw new FormatterInterruptedException(error);
        }
    }

    private List<String> arguments(List<String> paths) {
        List<String> arguments = new ArrayList<>(modeArguments());

        arguments.add("--color");
        arguments.add("never");
        if (preset != null && !preset.isBlank()) {
            arguments.add("--preset");
            arguments.add(preset);
        }
        if (settings != null) {
            new TreeMap<>(settings).forEach((key, value) -> {
                arguments.add("--set");
                arguments.add(key + "=" + value);
            });
        }
        if (configFile != null) {
            arguments.add("--config-file");
            arguments.add(configFile.getAbsolutePath());
        }
        if (since != null && !since.isBlank()) {
            arguments.add("--since");
            arguments.add(since);
        } else if (changedOnly) {
            arguments.add("--changed");
        }
        if (jobs != null) {
            arguments.add("--jobs");
            arguments.add(jobs.toString());
        }
        arguments.add("--");
        arguments.addAll(paths);
        return arguments;
    }

    private List<String> existingPaths(File baseDirectory) {
        Path base = normalize(baseDirectory);

        return Stream.concat(sources == null ? defaultSources().stream() : sources.stream(), additional().stream())
                .filter(File::exists)
                .map(JavaFormatterMojo::normalize)
                .map(path -> path.startsWith(base) && !path.equals(base) ? base.relativize(path) : path)
                .map(Path::toString)
                .sorted()
                .distinct()
                .toList();
    }

    private List<File> additional() {
        return additionalSources == null ? List.of() : additionalSources;
    }

    private List<File> defaultSources() {
        Path buildDirectory = normalize(new File(project.getBuild().getDirectory()));
        List<File> files = new ArrayList<>();

        Stream.concat(project.getCompileSourceRoots().stream(), project.getTestCompileSourceRoots().stream())
                .map(this::resolve)
                .filter(directory -> !normalize(directory).startsWith(buildDirectory))
                .forEach(files::add);
        if (project.getFile() != null) {
            files.add(project.getFile());
        }
        return files;
    }

    private File resolve(String root) {
        File file = new File(root);

        return file.isAbsolute() ? file : new File(project.getBasedir(), root);
    }

    private static Path normalize(File file) {
        return file.toPath().toAbsolutePath().normalize();
    }

    protected void logLines(String output) {
        output.lines().filter(line -> !line.isBlank()).forEach(getLog()::info);
    }

    private record Result(int exitCode, String output) {}
}
