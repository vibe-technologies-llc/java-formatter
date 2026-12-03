package javaformatter.gradle;

import org.gradle.api.tasks.UntrackedTask;

import java.util.List;

@UntrackedTask(because = "java-formatter rewrites its own inputs and reads configuration files Gradle does not track")
public abstract class JavaFormat extends JavaFormatterTask {
    @Override
    protected List<String> modeArguments() {
        return List.of();
    }

    @Override
    protected void handle(int exitCode, String output) {
        if (exitCode != EXIT_SUCCESS) {
            throw new FormatterFailedException(exitCode, output);
        }
        logLines(output);
    }
}
