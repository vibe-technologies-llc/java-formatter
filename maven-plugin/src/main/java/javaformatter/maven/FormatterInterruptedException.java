package javaformatter.maven;

import org.apache.maven.plugin.MojoExecutionException;

public final class FormatterInterruptedException extends MojoExecutionException {
    private static final long serialVersionUID = 1L;

    public FormatterInterruptedException(InterruptedException cause) {
        super("Interrupted while waiting for java-formatter", cause);
    }
}
