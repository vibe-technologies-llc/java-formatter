package javaformatter.gradle;

import org.gradle.api.DefaultTask;
import org.gradle.api.file.ConfigurableFileCollection;
import org.gradle.api.file.DirectoryProperty;
import org.gradle.api.file.RegularFileProperty;
import org.gradle.api.provider.MapProperty;
import org.gradle.api.provider.Property;
import org.gradle.api.tasks.IgnoreEmptyDirectories;
import org.gradle.api.tasks.Input;
import org.gradle.api.tasks.InputFile;
import org.gradle.api.tasks.InputFiles;
import org.gradle.api.tasks.Internal;
import org.gradle.api.tasks.Optional;
import org.gradle.api.tasks.PathSensitive;
import org.gradle.api.tasks.PathSensitivity;
import org.gradle.api.tasks.TaskAction;
import org.gradle.process.ExecOperations;
import org.gradle.process.ExecResult;
import org.gradle.work.DisableCachingByDefault;

import javax.inject.Inject;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

@DisableCachingByDefault(because = "java-formatter reads configuration files Gradle does not track")
public abstract class JavaFormatterTask extends DefaultTask {
    static final int EXIT_SUCCESS = 0;
    static final int EXIT_WOULD_CHANGE = 1;

    @Input
    public abstract Property<String> getExecutable();

    @InputFiles
    @IgnoreEmptyDirectories
    @PathSensitive(PathSensitivity.RELATIVE)
    public abstract ConfigurableFileCollection getSource();

    @Input
    @Optional
    public abstract Property<String> getPreset();

    @Input
    public abstract MapProperty<String, String> getSettings();

    @InputFile
    @Optional
    @PathSensitive(PathSensitivity.NONE)
    public abstract RegularFileProperty getConfigFile();

    @Input
    @Optional
    public abstract Property<Integer> getJobs();

    @Input
    public abstract Property<Boolean> getChangedOnly();

    @Input
    @Optional
    public abstract Property<String> getSince();

    @Input
    public abstract Property<Boolean> getChangedLinesOnly();

    @Internal
    public abstract DirectoryProperty getProjectDirectory();

    @Inject
    protected abstract ExecOperations getExecOperations();

    protected abstract List<String> modeArguments();

    protected abstract void handle(int exitCode, String output);

    @TaskAction
    public void run() {
        File projectDirectory = getProjectDirectory().get().getAsFile();
        List<String> paths = existingPaths(projectDirectory);

        if (paths.isEmpty()) {
            setDidWork(false);
            return;
        }

        File executable = ExecutableLocator.locate(getExecutable().get(), projectDirectory);
        List<String> arguments = arguments(paths);
        ByteArrayOutputStream output = new ByteArrayOutputStream();

        ExecResult result = getExecOperations().exec(spec -> {
            spec.setExecutable(executable.getAbsolutePath());
            spec.setArgs(arguments);
            spec.setWorkingDir(projectDirectory);
            spec.setIgnoreExitValue(true);
            spec.setStandardOutput(output);
            spec.setErrorOutput(output);
        });

        handle(result.getExitValue(), output.toString(StandardCharsets.UTF_8));
    }

    private List<String> arguments(List<String> paths) {
        List<String> arguments = new ArrayList<>(modeArguments());
        Map<String, String> settings = new TreeMap<>(getSettings().get());

        arguments.add("--color");
        arguments.add("never");
        if (getPreset().isPresent()) {
            arguments.add("--preset");
            arguments.add(getPreset().get());
        }
        settings.forEach((key, value) -> {
            arguments.add("--set");
            arguments.add(key + "=" + value);
        });
        if (getConfigFile().isPresent()) {
            arguments.add("--config-file");
            arguments.add(getConfigFile().get().getAsFile().getAbsolutePath());
        }
        if (getSince().isPresent()) {
            arguments.add("--since");
            arguments.add(getSince().get());
        } else if (getChangedOnly().get()) {
            arguments.add("--changed");
        }
        if (getChangedLinesOnly().get()) {
            arguments.add("--git-diff");
        }
        if (getJobs().isPresent()) {
            arguments.add("--jobs");
            arguments.add(getJobs().get().toString());
        }
        arguments.add("--");
        arguments.addAll(paths);
        return arguments;
    }

    private List<String> existingPaths(File projectDirectory) {
        Path base = projectDirectory.toPath().toAbsolutePath().normalize();

        return getSource()
                .getFiles()
                .stream()
                .filter(File::exists)
                .map(file -> file.toPath().toAbsolutePath().normalize())
                .map(path -> path.startsWith(base) && !path.equals(base) ? base.relativize(path) : path)
                .map(Path::toString)
                .sorted()
                .distinct()
                .toList();
    }

    protected void logLines(String output) {
        output.lines().filter(line -> !line.isBlank()).forEach(getLogger()::lifecycle);
    }
}
