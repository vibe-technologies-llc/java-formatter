package javaformatter.gradle;

import org.gradle.api.GradleException;

public final class UnformattedSourcesException extends GradleException {
    private static final long serialVersionUID = 1L;

    public UnformattedSourcesException(String report, String formatTaskPath) {
        super(
                String.join(
                        System.lineSeparator(),
                        "Some files are not formatted:",
                        report.strip(),
                        "Run " + formatTaskPath + " to format them."));
    }
}
