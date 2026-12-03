package javaformatter.gradle;

import org.gradle.api.provider.Property;
import org.gradle.api.tasks.Internal;
import org.gradle.api.tasks.UntrackedTask;

import java.util.List;

@UntrackedTask(because = "java-formatter reads configuration files Gradle does not track")
public abstract class JavaFormatCheck extends JavaFormatterTask {
    @Internal
    public abstract Property<String> getFormatTaskPath();

    @Override
    protected List<String> modeArguments() {
        return List.of("--check");
    }

    @Override
    protected void handle(int exitCode, String output) {
        switch (exitCode) {
            case EXIT_SUCCESS -> logLines(output);
            case EXIT_WOULD_CHANGE -> throw new UnformattedSourcesException(output, getFormatTaskPath().get());
            default -> throw new FormatterFailedException(exitCode, output);
        }
    }
}
