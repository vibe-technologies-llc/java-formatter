package javaformatter.maven;

import org.apache.maven.plugin.MojoExecutionException;
import org.apache.maven.plugin.MojoFailureException;
import org.apache.maven.plugins.annotations.LifecyclePhase;
import org.apache.maven.plugins.annotations.Mojo;

import java.util.List;

@Mojo(name = "check", defaultPhase = LifecyclePhase.VERIFY, threadSafe = true)
public final class CheckMojo extends JavaFormatterMojo {
    @Override
    protected List<String> modeArguments() {
        return List.of("--check");
    }

    @Override
    protected void handle(int exitCode, String output) throws MojoExecutionException, MojoFailureException {
        switch (exitCode) {
            case EXIT_SUCCESS -> logLines(output);
            case EXIT_WOULD_CHANGE -> throw new UnformattedSourcesException(output);
            default -> throw new FormatterFailedException(exitCode, output);
        }
    }
}
