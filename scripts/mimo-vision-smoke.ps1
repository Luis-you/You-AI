param(
    [string]$BaseUrl = "https://api.xiaomimimo.com/v1",
    [string]$Model = "mimo-v2.5",
    [int]$MaxTokens = 512
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Net.Http
Add-Type -AssemblyName System.Drawing

$apiKey = $env:YOU_AI_MIMO_API_KEY
if ([string]::IsNullOrWhiteSpace($apiKey)) {
    throw "Set YOU_AI_MIMO_API_KEY for this process before running the smoke test."
}

function New-TestImageDataUrl {
    $bitmap = [System.Drawing.Bitmap]::new(360, 180)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $stream = [System.IO.MemoryStream]::new()

    try {
        $graphics.Clear([System.Drawing.Color]::White)
        $graphics.FillRectangle([System.Drawing.Brushes]::LimeGreen, 20, 35, 85, 110)
        $graphics.FillEllipse([System.Drawing.Brushes]::Orange, 130, 40, 100, 100)
        $triangle = [System.Drawing.Point[]]@(
            [System.Drawing.Point]::new(292, 28),
            [System.Drawing.Point]::new(245, 145),
            [System.Drawing.Point]::new(339, 145)
        )
        $graphics.FillPolygon([System.Drawing.Brushes]::Purple, $triangle)
        $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
        return "data:image/png;base64,$([Convert]::ToBase64String($stream.ToArray()))"
    }
    finally {
        $stream.Dispose()
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}

function Get-UsageSummary($response) {
    if ($null -eq $response.usage) { return $null }
    return [ordered]@{
        promptTokens = $response.usage.prompt_tokens
        completionTokens = $response.usage.completion_tokens
        totalTokens = $response.usage.total_tokens
    }
}

function Get-NonEmptyStringLengths($value) {
    $summary = [ordered]@{}
    if ($null -eq $value) { return $summary }
    foreach ($property in $value.PSObject.Properties) {
        if ($property.Value -is [string] -and -not [string]::IsNullOrEmpty($property.Value)) {
            $summary[$property.Name] = $property.Value.Length
        }
    }
    return $summary
}

$endpoint = "$($BaseUrl.TrimEnd('/'))/chat/completions"
$payload = [ordered]@{
    model = $Model
    messages = @(
        [ordered]@{
            role = "user"
            content = @(
                [ordered]@{
                    type = "image_url"
                    image_url = [ordered]@{ url = New-TestImageDataUrl }
                },
                [ordered]@{
                    type = "text"
                    text = "Inspect the attached image. Return one compact JSON object with keys left, center, and right. Describe the object in each position using its color and shape."
                }
            )
        }
    )
    max_tokens = $MaxTokens
    temperature = 0
}

$client = [System.Net.Http.HttpClient]::new()
$client.Timeout = [TimeSpan]::FromSeconds(30)

try {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Post, $endpoint)
    [void]$request.Headers.TryAddWithoutValidation("api-key", $apiKey)
    $json = $payload | ConvertTo-Json -Depth 8 -Compress
    $request.Content = [System.Net.Http.StringContent]::new($json, [System.Text.Encoding]::UTF8, "application/json")
    $response = $client.SendAsync($request).GetAwaiter().GetResult()
    $body = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
    $watch.Stop()

    if (-not $response.IsSuccessStatusCode) {
        throw "Vision request failed with HTTP $([int]$response.StatusCode)."
    }

    $responseJson = $body | ConvertFrom-Json
    $message = $responseJson.choices[0].message
    $content = [string]$message.content
    $normalizedContent = $content.ToLowerInvariant()
    $visualChecks = [ordered]@{
        leftColor = @("green", "lime")
        leftShape = @("rectangle", "rectangular")
        centerColor = @("orange")
        centerShape = @("circle", "circular")
        rightColor = @("purple", "violet")
        rightShape = @("triangle", "triangular")
    }
    $matchedChecks = @(
        $visualChecks.GetEnumerator() | Where-Object {
            $terms = $_.Value
            $terms | Where-Object { $normalizedContent.Contains($_) } | Select-Object -First 1
        }
    )

    [pscustomobject]@{
        model = $Model
        httpStatus = [int]$response.StatusCode
        latencyMs = $watch.ElapsedMilliseconds
        responseMessageFields = Get-NonEmptyStringLengths $message
        usage = Get-UsageSummary $responseJson
        finalContentReceived = -not [string]::IsNullOrWhiteSpace($content)
        matchedVisualChecks = $matchedChecks.Count
        expectedVisualChecks = $visualChecks.Count
        semanticCheckPassed = $matchedChecks.Count -eq $visualChecks.Count
    } | ConvertTo-Json -Depth 4
}
finally {
    $client.Dispose()
}
