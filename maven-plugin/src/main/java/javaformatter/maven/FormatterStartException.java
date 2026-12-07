package javaformatter.maven;

import org.apache.maven.plugin.MojoExecutionException;

import java.io.File;
import java.io.IOException;

public final class FormatterStartException extends MojoExecutionException {
    private static final long serialVersionUID = 1L;

    public FormatterStartException(File executable, IOException cause) {
        super("java-formatter could not be run as " + executable.getPath() + ": " + cause.getMessage(), cause);
    }
}
