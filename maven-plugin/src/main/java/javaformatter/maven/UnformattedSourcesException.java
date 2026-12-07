package javaformatter.maven;

import org.apache.maven.plugin.MojoFailureException;

public final class UnformattedSourcesException extends MojoFailureException {
    private static final long serialVersionUID = 1L;

    public UnformattedSourcesException(String report) {
        super(
                String.join(
                        System.lineSeparator(),
                        "Some files are not formatted:",
                        report.strip(),
                        "Run mvn java-formatter:format to format them."));
    }
}
