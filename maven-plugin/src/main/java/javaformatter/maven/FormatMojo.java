package javaformatter.maven;

import org.apache.maven.plugin.MojoExecution;
import org.apache.maven.plugin.MojoExecutionException;
import org.apache.maven.plugins.annotations.LifecyclePhase;
import org.apache.maven.plugins.annotations.Mojo;
import org.apache.maven.plugins.annotations.Parameter;

import java.util.List;
import java.util.Optional;

@Mojo(name = "format", defaultPhase = LifecyclePhase.PROCESS_SOURCES, threadSafe = true)
public final class FormatMojo extends JavaFormatterMojo {
    @Parameter(defaultValue = "${mojoExecution}", readonly = true, required = true)
    private MojoExecution mojoExecution;

    @Parameter(property = "java-formatter.formatBeforeCompile", defaultValue = "true")
    private boolean formatBeforeCompile;

    @Override
    protected Optional<String> skipReason() {
        if (formatBeforeCompile || mojoExecution.getSource() == MojoExecution.Source.CLI) {
            return Optional.empty();
        }
        return Optional.of("java-formatter.formatBeforeCompile is false");
    }

    @Override
    protected List<String> modeArguments() {
        return List.of();
    }

    @Override
    protected void handle(int exitCode, String output) throws MojoExecutionException {
        if (exitCode != EXIT_SUCCESS) {
            throw new FormatterFailedException(exitCode, output);
        }
        logLines(output);
    }
}
