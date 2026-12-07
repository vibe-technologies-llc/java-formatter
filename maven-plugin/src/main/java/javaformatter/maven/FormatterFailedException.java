package javaformatter.maven;

import org.apache.maven.plugin.MojoExecutionException;

public final class FormatterFailedException extends MojoExecutionException {
    private static final long serialVersionUID = 1L;

    private final int exitCode;

    public FormatterFailedException(int exitCode, String output) {
        super("java-formatter failed with exit code " + exitCode + ":" + System.lineSeparator() + output.strip());
        this.exitCode = exitCode;
    }

    public int getExitCode() {
        return exitCode;
    }
}
