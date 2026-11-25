import { useReview } from '../../context/ReviewContext';
import { ActivityTimeline } from './ActivityTimeline';
import { InfoRail } from './InfoRail';
import { PRMarkdown } from './PRMarkdown';
import { SummaryHeader } from './SummaryHeader';

/** The Summary tab: header, then description and activity beside the info rail. */
export function PRSummary() {
  const { prData } = useReview();
  if (!prData) return null;

  return (
    <div className="@container h-full overflow-y-auto">
      <div className="mx-auto max-w-5xl p-6">
        <SummaryHeader />
        <div className="grid grid-cols-1 gap-8 @3xl:grid-cols-[minmax(0,1fr)_16rem]">
          <div className="min-w-0">
            <PRMarkdown body={prData.body} empty="No description provided." />
            <div className="mt-8">
              <ActivityTimeline />
            </div>
          </div>
          <div className="@3xl:order-last order-first">
            <InfoRail />
          </div>
        </div>
      </div>
    </div>
  );
}
